//! Compiling the AST of rs-dsl into the rules the engine runs.
//!
//! [`Rules::compile`] resolves every name once and checks what the engine
//! needs to run a game without panicking: names exist and have the right
//! kind, keys match `per`, constant positions hold constants, `actor` is
//! used only where it is defined, blocks hold only the statements they
//! allow. Each failure is an `E2xxx` code of section 15.2. This is not the
//! validator of US-104: it does not check types of expressions, reachability
//! or zone sources; type errors that slip through are rule errors when the
//! expression runs, never panics.
//!
//! The engine knows no game (E-7): everything here comes from the AST.

use std::collections::BTreeMap;
use std::sync::Arc;

use rs_dsl::Span;
use rs_dsl::ast::{self, Amount, AssignOp as AstAssignOp, BinaryOp, Expr, Program, Stmt, UnaryOp};

use crate::data::ParamValue;
use crate::error::{ErrorCode, Operation, RuleError, Run, fault};
use crate::ir::{
    AssignOp, BinOp, Ex, ExKind, Fold, KeyTy, SetEx, SetKind, SpecialAttr, St, StKind, TypeIr,
    Value, ZoneRefIr,
};

/// Deepest nesting of blocks and expressions the engine accepts in an AST.
/// The parser stops at 20 levels (section 4.4); an AST built another way
/// is checked here, so that the recursive interpreter cannot run out of
/// stack (N-8).
pub(crate) const MAX_NESTING: u32 = 128;

/// Names of the language that a game cannot declare (section 3.7).
const PREDECLARED: [&str; 17] = [
    "player",
    "actor",
    "turns",
    "count",
    "top",
    "at",
    "next",
    "seat",
    "min",
    "max",
    "any",
    "sum",
    "neighbors",
    "adjacent",
    "parallel",
    "connected",
    "longest_trail",
];

/// Validated, compiled rules of one game: immutable, cheap to clone and
/// shared by every state of every game created from them.
#[derive(Clone, Debug)]
pub struct Rules(pub(crate) Arc<Compiled>);

impl Rules {
    /// Compiles a parsed program (rs-dsl's AST, section 13).
    ///
    /// # Errors
    ///
    /// An `E2xxx` error (operation [`Operation::Compile`]) when the rules
    /// cannot be run: an unknown or misused name, a missing required
    /// section, a key that does not match `per`, a non-constant expression
    /// in a constant position, a statement not allowed in its block.
    pub fn compile(program: &Program) -> Result<Rules, RuleError> {
        compile(program)
            .map(|c| Rules(Arc::new(c)))
            .map_err(|f| RuleError::from_fault(*f, Operation::Compile))
    }

    /// The game's name (the identifier after `game`).
    pub fn game_name(&self) -> &str {
        &self.0.game
    }

    /// The smallest and largest player count of `players`.
    pub fn player_counts(&self) -> (u32, u32) {
        self.0.players
    }

    /// Every param with its default, in declaration order.
    pub fn param_defaults(&self) -> Vec<(String, ParamValue)> {
        self.0
            .params
            .iter()
            .map(|p| (p.name.clone(), p.default))
            .collect()
    }

    /// Action names in declaration order.
    pub fn action_names(&self) -> Vec<&str> {
        self.0.actions.iter().map(|a| a.name.as_str()).collect()
    }

    /// Step names in declaration order.
    pub fn step_names(&self) -> Vec<&str> {
        self.0.steps.iter().map(|s| s.name.as_str()).collect()
    }

    /// Invariant names in declaration order.
    pub fn invariant_names(&self) -> Vec<&str> {
        self.0.invariants.iter().map(|i| i.name.as_str()).collect()
    }
}

/// Node value (type, index) to the node values joined to it.
pub(crate) type Adjacency = BTreeMap<(u32, u32), Vec<(u32, u32)>>;

#[derive(Debug)]
pub(crate) struct Compiled {
    pub(crate) game: String,
    pub(crate) params: Vec<ParamIr>,
    pub(crate) players: (u32, u32),
    pub(crate) sym_types: Vec<SymType>,
    /// For each node value, the node values joined to it by an edge of its
    /// graph, in canonical order (type, then index), without repeats.
    pub(crate) adjacency: Adjacency,
    pub(crate) grids: Vec<GridIr>,
    pub(crate) kinds: Vec<KindIr>,
    pub(crate) counters: Vec<CounterIr>,
    pub(crate) zones: Vec<ZoneIr>,
    pub(crate) setup: Body,
    pub(crate) steps: Vec<StepIr>,
    pub(crate) actions: Vec<ActionIr>,
    pub(crate) triggers: Vec<TriggerIr>,
    pub(crate) conditions: Vec<ConditionIr>,
    pub(crate) scoring: Option<ScoringIr>,
    pub(crate) invariants: Vec<InvariantIr>,
    /// Names of the fields read with `x.f`, indexed by `ExKind::Attr::name`.
    pub(crate) attr_names: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct ParamIr {
    pub(crate) name: String,
    pub(crate) kind: ParamKind,
    pub(crate) default: ParamValue,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ParamKind {
    Int { min: i64, max: i64 },
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SymKind {
    Enum,
    Node,
    /// An edge type; `ends` of the [`SymType`] hold its end nodes.
    Edge,
}

#[derive(Debug)]
pub(crate) struct SymType {
    pub(crate) name: String,
    pub(crate) kind: SymKind,
    pub(crate) values: Vec<String>,
    /// For an edge type, the end nodes `a` and `b` of each edge.
    pub(crate) ends: Vec<(Value, Value)>,
}

#[derive(Debug)]
pub(crate) struct GridIr {
    pub(crate) cell: String,
    pub(crate) width: Ex,
    pub(crate) height: Ex,
}

#[derive(Debug)]
pub(crate) struct FieldIr {
    pub(crate) name: String,
    pub(crate) ty: TypeIr,
    /// Index into the attribute names, for `x.f`.
    pub(crate) attr: u32,
}

#[derive(Debug)]
pub(crate) struct KindIr {
    pub(crate) name: String,
    pub(crate) fields: Vec<FieldIr>,
    pub(crate) copies: Option<Ex>,
    pub(crate) start: ZoneRefIr,
}

#[derive(Debug)]
pub(crate) struct CounterIr {
    pub(crate) name: String,
    pub(crate) per: Option<KeyTy>,
    pub(crate) min: Ex,
    pub(crate) max: Ex,
    pub(crate) default: Ex,
    pub(crate) span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visibility {
    Public,
    Owner,
    Hidden,
}

#[derive(Debug)]
pub(crate) struct ZoneIr {
    pub(crate) name: String,
    pub(crate) per: Option<KeyTy>,
    pub(crate) visibility: Visibility,
    pub(crate) ordered: bool,
}

/// Statements with the number of local slots their frame needs.
#[derive(Debug, Default)]
pub(crate) struct Body {
    pub(crate) stmts: Vec<St>,
    pub(crate) slots: u32,
}

#[derive(Debug)]
pub(crate) struct StepIr {
    pub(crate) name: String,
    /// Action indices of `choose`, in list order.
    pub(crate) choose: Vec<u32>,
}

#[derive(Debug)]
pub(crate) struct ActionIr {
    pub(crate) name: String,
    /// Parameters; their values take frame slots 0 to n - 1.
    pub(crate) params: Vec<FieldIr>,
    pub(crate) require: Vec<Ex>,
    pub(crate) cost: Vec<St>,
    pub(crate) effect: Vec<St>,
    pub(crate) slots: u32,
    pub(crate) span: Span,
}

/// Which zone instance an `emptied` trigger watches.
#[derive(Debug)]
pub(crate) enum EmptiedKey {
    /// A zone without `per`.
    None,
    /// A zone keyed by a constant.
    Const(Ex),
    /// A zone keyed by the trigger's own `per` key.
    PerKey,
}

#[derive(Debug)]
pub(crate) struct TriggerIr {
    pub(crate) name: String,
    /// The `per` key; its value is frame slot 0.
    pub(crate) per: Option<KeyTy>,
    pub(crate) zone: u32,
    pub(crate) zone_key: EmptiedKey,
    pub(crate) when: Option<Ex>,
    pub(crate) effect: Vec<St>,
    pub(crate) slots: u32,
    pub(crate) span: Span,
}

#[derive(Debug)]
pub(crate) enum OutcomeIr {
    Win(Ex),
    Lose(Ex),
    Draw,
    ByScore,
}

#[derive(Debug)]
pub(crate) struct ConditionIr {
    pub(crate) name: String,
    /// The `per` key; its value is frame slot 0.
    pub(crate) per: Option<KeyTy>,
    pub(crate) when: Ex,
    pub(crate) outcome: OutcomeIr,
    pub(crate) slots: u32,
}

#[derive(Debug)]
pub(crate) struct ScoringIr {
    pub(crate) final_block: Body,
    /// `per player` counters.
    pub(crate) rank_by: Vec<u32>,
}

#[derive(Debug)]
pub(crate) struct InvariantIr {
    pub(crate) name: String,
    pub(crate) expr: Ex,
    pub(crate) slots: u32,
}

// ---------------------------------------------------------------------------
// Compilation.
// ---------------------------------------------------------------------------

/// What a global name refers to (section 6.1).
#[derive(Clone, Copy, Debug)]
enum Global {
    Other,
    Param(u32),
    Counter(u32),
    Zone(u32),
    SymType(u32),
    SymValue(u32, u32),
    CellType(u32),
    Action(u32),
}

/// Where an expression stands: whether `actor` is defined, whether it must
/// be constant.
#[derive(Clone, Copy, Debug)]
struct Cx {
    actor: bool,
    constant: bool,
}

const RUN_ACTOR: Cx = Cx {
    actor: true,
    constant: false,
};
const RUN_NO_ACTOR: Cx = Cx {
    actor: false,
    constant: false,
};
const CONSTANT: Cx = Cx {
    actor: false,
    constant: true,
};

/// Which statements a block allows (section 7.9, 7.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Any,
    Cost,
    Final,
}

/// Local names in scope and their frame slots.
#[derive(Debug, Default)]
struct Scope {
    vars: Vec<(String, u32)>,
    next: u32,
    max: u32,
}

impl Scope {
    fn lookup(&self, name: &str) -> Option<u32> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, s)| *s)
    }

    fn push(&mut self, name: &str) -> u32 {
        let slot = self.next;
        self.vars.push((name.to_owned(), slot));
        self.next = self.next.saturating_add(1);
        self.max = self.max.max(self.next);
        slot
    }

    fn mark(&self) -> (usize, u32) {
        (self.vars.len(), self.next)
    }

    fn reset(&mut self, mark: (usize, u32)) {
        self.vars.truncate(mark.0);
        self.next = mark.1;
    }
}

struct Compiler<'p> {
    program: &'p Program,
    globals: BTreeMap<String, Global>,
    params: Vec<ParamIr>,
    sym_types: Vec<SymType>,
    grids: Vec<GridIr>,
    counter_per: Vec<Option<KeyTy>>,
    zones: Vec<ZoneIr>,
    attr_names: Vec<String>,
}

fn idx(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn compile(program: &Program) -> Run<Compiled> {
    let game = program
        .game
        .as_ref()
        .ok_or_else(|| fault(ErrorCode::E2001, Span::default(), "missing section `game`"))?;
    let players = program.players.as_ref().ok_or_else(|| {
        fault(
            ErrorCode::E2001,
            Span::default(),
            "missing section `players`",
        )
    })?;
    let turn = program
        .turn
        .as_ref()
        .ok_or_else(|| fault(ErrorCode::E2001, Span::default(), "missing section `turn`"))?;
    if program.end.is_empty() {
        return Err(fault(
            ErrorCode::E2019,
            Span::default(),
            "no end condition: add a `condition` to `end`",
        ));
    }
    let (pmin, pmax) = (players.min, players.max);
    if pmin < 1 || pmin > pmax || pmax > 64 {
        return Err(fault(
            ErrorCode::E2029,
            players.span.get(),
            format!("invalid player count `{pmin} to {pmax}`: use 1 to 64 players"),
        ));
    }
    let players = (
        u32::try_from(pmin).unwrap_or(1),
        u32::try_from(pmax).unwrap_or(1),
    );

    let mut c = Compiler {
        program,
        globals: BTreeMap::new(),
        params: Vec::new(),
        sym_types: Vec::new(),
        grids: Vec::new(),
        counter_per: Vec::new(),
        zones: Vec::new(),
        attr_names: Vec::new(),
    };
    c.declare(&game.name, Global::Other, game.span.get())?;
    c.declare_all()?;

    // Board: edges and adjacency.
    let adjacency = c.board()?;
    // Grid sizes are constant expressions.
    for (i, g) in program
        .board
        .iter()
        .filter_map(|b| match b {
            ast::Board::Grid(g) => Some(g),
            ast::Board::Graph(_) => None,
        })
        .enumerate()
    {
        let width = c.expr(&g.width, &mut Scope::default(), CONSTANT, 0)?;
        let height = c.expr(&g.height, &mut Scope::default(), CONSTANT, 0)?;
        if let Some(grid) = c.grids.get_mut(i) {
            grid.width = width;
            grid.height = height;
        }
    }

    // Zones and counters have their `per` keys resolved in `declare_all`.
    let mut counters = Vec::new();
    let mut kinds = Vec::new();
    for comp in &program.components {
        match comp {
            ast::Component::Counter(k) => {
                let per = c.counter_per.get(counters.len()).copied().flatten();
                counters.push(CounterIr {
                    name: k.name.clone(),
                    per,
                    min: c.expr(&k.min, &mut Scope::default(), CONSTANT, 0)?,
                    max: c.expr(&k.max, &mut Scope::default(), CONSTANT, 0)?,
                    default: c.expr(&k.default, &mut Scope::default(), CONSTANT, 0)?,
                    span: k.span.get(),
                });
            }
            ast::Component::Token(t) => {
                kinds.push(c.kind(&t.name, &[], t.copies.as_ref(), &t.start)?);
            }
            ast::Component::Card(k) => {
                kinds.push(c.kind(&k.name, &k.fields, k.copies.as_ref(), &k.start)?);
            }
            ast::Component::Enum(_) => {}
        }
    }

    let setup = c.body(&program.setup, Scope::default(), RUN_NO_ACTOR, Block::Any)?;

    if turn.order != "seats" {
        return Err(fault(
            ErrorCode::E2002,
            turn.span.get(),
            format!(
                "unknown turn order `{}`: the only order is `seats`",
                turn.order
            ),
        ));
    }
    if turn.steps.is_empty() {
        return Err(fault(
            ErrorCode::E2001,
            turn.span.get(),
            "`turn` needs at least one `step`",
        ));
    }
    let mut steps = Vec::new();
    for s in &turn.steps {
        let mut choose: Vec<u32> = Vec::new();
        for name in &s.choose {
            let Some(Global::Action(a)) = c.globals.get(name).copied() else {
                return Err(fault(
                    ErrorCode::E2004,
                    s.span.get(),
                    format!("unknown action `{name}` in step `{}`", s.name),
                ));
            };
            if choose.contains(&a) {
                return Err(fault(
                    ErrorCode::E2024,
                    s.span.get(),
                    format!("action `{name}` is listed twice in step `{}`", s.name),
                ));
            }
            choose.push(a);
        }
        steps.push(StepIr {
            name: s.name.clone(),
            choose,
        });
    }

    let mut actions = Vec::new();
    for a in &program.actions {
        actions.push(c.action(a)?);
    }
    let mut triggers = Vec::new();
    for t in &program.triggers {
        triggers.push(c.trigger(t)?);
    }
    let mut conditions = Vec::new();
    for k in &program.end {
        conditions.push(c.condition(k)?);
    }
    let scoring = match &program.scoring {
        None => None,
        Some(s) => {
            let mut rank_by = Vec::new();
            for name in &s.rank_by {
                match c.globals.get(name).copied() {
                    Some(Global::Counter(i))
                        if c.counter_per.get(i as usize).copied().flatten()
                            == Some(KeyTy::Player) =>
                    {
                        rank_by.push(i);
                    }
                    _ => {
                        return Err(fault(
                            ErrorCode::E2025,
                            s.span.get(),
                            format!("`rank_by` entry `{name}` is not a `per player` counter"),
                        ));
                    }
                }
            }
            let final_block = match &s.final_block {
                Some(stmts) => c.body(stmts, Scope::default(), RUN_NO_ACTOR, Block::Final)?,
                None => Body::default(),
            };
            Some(ScoringIr {
                final_block,
                rank_by,
            })
        }
    };
    if scoring.is_none()
        && conditions
            .iter()
            .any(|k| matches!(k.outcome, OutcomeIr::ByScore))
    {
        return Err(fault(
            ErrorCode::E2026,
            Span::default(),
            "`by_score` needs a `scoring` section",
        ));
    }
    let mut invariants = Vec::new();
    for inv in &program.invariants {
        let mut scope = Scope::default();
        let expr = c.expr(&inv.expr, &mut scope, RUN_NO_ACTOR, 0)?;
        invariants.push(InvariantIr {
            name: inv.name.clone(),
            expr,
            slots: scope.max,
        });
    }

    Ok(Compiled {
        game: game.name.clone(),
        params: c.params,
        players,
        sym_types: c.sym_types,
        adjacency,
        grids: c.grids,
        kinds,
        counters,
        zones: c.zones,
        setup,
        steps,
        actions,
        triggers,
        conditions,
        scoring,
        invariants,
        attr_names: c.attr_names,
    })
}

impl Compiler<'_> {
    fn declare(&mut self, name: &str, g: Global, span: Span) -> Run<()> {
        if PREDECLARED.contains(&name) {
            return Err(fault(
                ErrorCode::E2006,
                span,
                format!("`{name}` is a name of the language, pick another one"),
            ));
        }
        if self.globals.insert(name.to_owned(), g).is_some() {
            return Err(fault(
                ErrorCode::E2006,
                span,
                format!("duplicate name `{name}`: all names of a game share one namespace"),
            ));
        }
        Ok(())
    }

    /// Registers every global name, so that later declarations can refer to
    /// earlier and later ones (a counter `per` an edge type of the board).
    fn declare_all(&mut self) -> Run<()> {
        let program = self.program;
        for p in &program.params {
            let kind = match &p.ty {
                ast::Type::BoolType { .. } => ParamKind::Bool,
                ast::Type::IntType { min, max, span } => {
                    let min = literal_int(min)?;
                    let max = literal_int(max)?;
                    if min > max || !within_53(min) || !within_53(max) {
                        return Err(fault(
                            ErrorCode::E2014,
                            span.get(),
                            format!("param `{}`: invalid range `{min} to {max}`", p.name),
                        ));
                    }
                    ParamKind::Int { min, max }
                }
                ast::Type::NamedType { span, .. } => {
                    return Err(fault(
                        ErrorCode::E2008,
                        span.get(),
                        format!("param `{}` must be `int A to B` or `bool`", p.name),
                    ));
                }
            };
            let default = match (&kind, &p.default) {
                (ParamKind::Bool, Expr::Bool { value, .. }) => ParamValue::Bool(*value),
                (ParamKind::Int { min, max }, e) => {
                    let v = literal_int(e)?;
                    if v < *min || v > *max {
                        return Err(fault(
                            ErrorCode::E2014,
                            e.span(),
                            format!("default of param `{}` is outside its range", p.name),
                        ));
                    }
                    ParamValue::Int(v)
                }
                (ParamKind::Bool, e) => {
                    return Err(fault(
                        ErrorCode::E2013,
                        e.span(),
                        format!("default of param `{}` must be `true` or `false`", p.name),
                    ));
                }
            };
            let i = idx(self.params.len());
            self.declare(&p.name, Global::Param(i), p.span.get())?;
            self.params.push(ParamIr {
                name: p.name.clone(),
                kind,
                default,
            });
        }
        for comp in &program.components {
            match comp {
                ast::Component::Enum(e) => {
                    if e.values.is_empty() {
                        return Err(fault(
                            ErrorCode::E2014,
                            e.span.get(),
                            format!("enum `{}` has no values", e.name),
                        ));
                    }
                    self.sym_type(&e.name, SymKind::Enum, &e.values, e.span.get())?;
                }
                ast::Component::Token(t) => {
                    self.declare(&t.name, Global::Other, t.span.get())?;
                }
                ast::Component::Card(k) => {
                    self.declare(&k.name, Global::Other, k.span.get())?;
                }
                ast::Component::Counter(_) => {}
            }
        }
        for b in &program.board {
            match b {
                ast::Board::Graph(g) => {
                    self.declare(&g.name, Global::Other, g.span.get())?;
                    if g.nodes.is_empty() {
                        return Err(fault(
                            ErrorCode::E2014,
                            g.span.get(),
                            format!("graph `{}` has no `node` declaration", g.name),
                        ));
                    }
                    for n in &g.nodes {
                        self.sym_type(&n.name, SymKind::Node, &n.values, n.span.get())?;
                    }
                    for e in &g.edges {
                        let names: Vec<String> = e.edges.iter().map(|x| x.name.clone()).collect();
                        self.sym_type(&e.name, SymKind::Edge, &names, e.span.get())?;
                    }
                }
                ast::Board::Grid(g) => {
                    self.declare(&g.name, Global::Other, g.span.get())?;
                    let i = idx(self.grids.len());
                    self.declare(&g.cell, Global::CellType(i), g.span.get())?;
                    self.grids.push(GridIr {
                        cell: g.cell.clone(),
                        width: placeholder(),
                        height: placeholder(),
                    });
                }
            }
        }
        for comp in &program.components {
            if let ast::Component::Counter(k) = comp {
                let i = idx(self.counter_per.len());
                self.declare(&k.name, Global::Counter(i), k.span.get())?;
                self.counter_per.push(None);
            }
        }
        for z in &program.zones {
            let i = idx(self.zones.len());
            self.declare(&z.name, Global::Zone(i), z.span.get())?;
            self.zones.push(ZoneIr {
                name: z.name.clone(),
                per: None,
                visibility: Visibility::Hidden,
                ordered: z.ordered,
            });
        }
        if let Some(turn) = &program.turn {
            for s in &turn.steps {
                self.declare(&s.name, Global::Other, s.span.get())?;
            }
        }
        for (i, a) in program.actions.iter().enumerate() {
            self.declare(&a.name, Global::Action(idx(i)), a.span.get())?;
        }
        for t in &program.triggers {
            self.declare(&t.name, Global::Other, t.span.get())?;
        }
        for k in &program.end {
            self.declare(&k.name, Global::Other, k.span.get())?;
        }
        for k in &program.invariants {
            self.declare(&k.name, Global::Other, k.span.get())?;
        }
        for k in &program.goals {
            self.declare(&k.name, Global::Other, k.span.get())?;
        }

        // `per` keys of counters and zones, now that every type is known.
        let mut ci = 0_usize;
        for comp in &program.components {
            if let ast::Component::Counter(k) = comp {
                let per = match &k.per {
                    Some(name) => Some(self.key_ty(name, k.span.get())?),
                    None => None,
                };
                if let Some(slot) = self.counter_per.get_mut(ci) {
                    *slot = per;
                }
                ci = ci.saturating_add(1);
            }
        }
        for (i, z) in program.zones.iter().enumerate() {
            let per = match &z.per {
                Some(name) => Some(self.key_ty(name, z.span.get())?),
                None => None,
            };
            let visibility = match z.visibility.as_str() {
                "public" => Visibility::Public,
                "hidden" => Visibility::Hidden,
                "owner" if per == Some(KeyTy::Player) => Visibility::Owner,
                "owner" => {
                    return Err(fault(
                        ErrorCode::E2011,
                        z.span.get(),
                        format!(
                            "zone `{}` has `owner` visibility without `per player`",
                            z.name
                        ),
                    ));
                }
                other => {
                    return Err(fault(
                        ErrorCode::E2002,
                        z.span.get(),
                        format!("unknown visibility `{other}`: use `public`, `owner` or `hidden`"),
                    ));
                }
            };
            if let Some(zone) = self.zones.get_mut(i) {
                zone.per = per;
                zone.visibility = visibility;
            }
        }
        Ok(())
    }

    fn sym_type(&mut self, name: &str, kind: SymKind, values: &[String], span: Span) -> Run<()> {
        let ty = idx(self.sym_types.len());
        self.declare(name, Global::SymType(ty), span)?;
        for (i, v) in values.iter().enumerate() {
            self.declare(v, Global::SymValue(ty, idx(i)), span)?;
        }
        self.sym_types.push(SymType {
            name: name.to_owned(),
            kind,
            values: values.to_vec(),
            ends: Vec::new(),
        });
        Ok(())
    }

    /// Edge ends and the adjacency of nodes (section 7.5).
    fn board(&mut self) -> Run<Adjacency> {
        let mut adjacency = Adjacency::new();
        for b in &self.program.board {
            let ast::Board::Graph(g) = b else { continue };
            let graph_nodes: Vec<&str> = g.nodes.iter().map(|n| n.name.as_str()).collect();
            for e in &g.edges {
                let Some(Global::SymType(ty)) = self.globals.get(&e.name).copied() else {
                    continue;
                };
                let mut ends = Vec::new();
                for edge in &e.edges {
                    let a = self.node_of(&edge.a, &graph_nodes, edge.span.get())?;
                    let b = self.node_of(&edge.b, &graph_nodes, edge.span.get())?;
                    if a == b {
                        return Err(fault(
                            ErrorCode::E2031,
                            edge.span.get(),
                            format!("edge `{}` joins `{}` to itself", edge.name, edge.a),
                        ));
                    }
                    for (x, y) in [(a, b), (b, a)] {
                        let list = adjacency.entry(x).or_default();
                        if !list.contains(&y) {
                            list.push(y);
                        }
                    }
                    ends.push((
                        Value::Sym { ty: a.0, idx: a.1 },
                        Value::Sym { ty: b.0, idx: b.1 },
                    ));
                }
                if let Some(t) = self.sym_types.get_mut(ty as usize) {
                    t.ends = ends;
                }
            }
        }
        for list in adjacency.values_mut() {
            list.sort_unstable();
        }
        Ok(adjacency)
    }

    fn node_of(&self, name: &str, graph_nodes: &[&str], span: Span) -> Run<(u32, u32)> {
        if let Some(Global::SymValue(ty, i)) = self.globals.get(name).copied()
            && let Some(t) = self.sym_types.get(ty as usize)
            && t.kind == SymKind::Node
            && graph_nodes.contains(&t.name.as_str())
        {
            return Ok((ty, i));
        }
        Err(fault(
            ErrorCode::E2031,
            span,
            format!("`{name}` is not a node of this graph"),
        ))
    }

    fn key_ty(&self, name: &str, span: Span) -> Run<KeyTy> {
        if name == "player" {
            return Ok(KeyTy::Player);
        }
        match self.globals.get(name).copied() {
            Some(Global::SymType(t)) => Ok(KeyTy::Sym(t)),
            Some(Global::CellType(g)) => Ok(KeyTy::Cell(g)),
            Some(_) => Err(fault(
                ErrorCode::E2027,
                span,
                format!(
                    "`{name}` cannot be a `per` key: use `player`, an enum, a node, edge or cell type"
                ),
            )),
            None => Err(fault(
                ErrorCode::E2005,
                span,
                format!("unknown type `{name}`"),
            )),
        }
    }

    fn attr(&mut self, name: &str) -> u32 {
        if let Some(i) = self.attr_names.iter().position(|n| n == name) {
            return idx(i);
        }
        self.attr_names.push(name.to_owned());
        idx(self.attr_names.len().saturating_sub(1))
    }

    fn type_ir(&mut self, ty: &ast::Type, allow_player: bool, what: &str) -> Run<TypeIr> {
        match ty {
            ast::Type::BoolType { .. } => Ok(TypeIr::Bool),
            ast::Type::IntType { min, max, .. } => Ok(TypeIr::Int {
                min: self.expr(min, &mut Scope::default(), CONSTANT, 0)?,
                max: self.expr(max, &mut Scope::default(), CONSTANT, 0)?,
            }),
            ast::Type::NamedType { name, span } => {
                if name == "player" && !allow_player {
                    return Err(fault(
                        ErrorCode::E2008,
                        span.get(),
                        format!("{what} cannot be of type `player`"),
                    ));
                }
                match self.key_ty(name, span.get()) {
                    Ok(k) => Ok(TypeIr::Key(k)),
                    Err(mut f) => {
                        f.code = ErrorCode::E2005;
                        f.message = format!("unknown type `{name}` of {what}");
                        Err(f)
                    }
                }
            }
        }
    }

    fn fields(
        &mut self,
        fields: &[ast::Field],
        allow_player: bool,
        what: &str,
    ) -> Run<Vec<FieldIr>> {
        let mut out: Vec<FieldIr> = Vec::new();
        for f in fields {
            if out.iter().any(|g| g.name == f.name) {
                return Err(fault(
                    ErrorCode::E2006,
                    f.span.get(),
                    format!("duplicate {what} `{}`", f.name),
                ));
            }
            let ty = self.type_ir(&f.ty, allow_player, what)?;
            let attr = self.attr(&f.name);
            out.push(FieldIr {
                name: f.name.clone(),
                ty,
                attr,
            });
        }
        Ok(out)
    }

    fn kind(
        &mut self,
        name: &str,
        fields: &[ast::Field],
        copies: Option<&Expr>,
        start: &ast::ZoneRef,
    ) -> Run<KindIr> {
        let fields = self.fields(fields, false, "a card field")?;
        let copies = match copies {
            Some(e) => Some(self.expr(e, &mut Scope::default(), CONSTANT, 0)?),
            None => None,
        };
        let start = self.zone_ref(start, &mut Scope::default(), CONSTANT, 0)?;
        if let Some(z) = self.zones.get(start.zone as usize)
            && z.per == Some(KeyTy::Player)
        {
            return Err(fault(
                ErrorCode::E2023,
                start.span,
                format!(
                    "`{name}` cannot start in the `per player` zone `{}`",
                    z.name
                ),
            ));
        }
        Ok(KindIr {
            name: name.to_owned(),
            fields,
            copies,
            start,
        })
    }

    fn action(&mut self, a: &ast::Action) -> Run<ActionIr> {
        let params = self.fields(&a.params, true, "an action parameter")?;
        let mut scope = Scope::default();
        for p in &params {
            self.local(&mut scope, &p.name, a.span.get())?;
        }
        let mut require = Vec::new();
        for r in &a.require {
            require.push(self.expr(&r.expr, &mut scope, RUN_ACTOR, 1)?);
        }
        let cost = match &a.cost {
            Some(stmts) => self.block(stmts, &mut scope, RUN_ACTOR, Block::Cost, 1)?,
            None => Vec::new(),
        };
        let effect = match &a.effect {
            Some(stmts) => self.block(stmts, &mut scope, RUN_ACTOR, Block::Any, 1)?,
            None => Vec::new(),
        };
        Ok(ActionIr {
            name: a.name.clone(),
            params,
            require,
            cost,
            effect,
            slots: scope.max,
            span: a.span.get(),
        })
    }

    fn per_scope(&self, per: Option<&String>, span: Span) -> Run<(Option<KeyTy>, Scope)> {
        let mut scope = Scope::default();
        let per = match per {
            Some(name) => {
                let k = self.key_ty(name, span)?;
                scope.push(name);
                Some(k)
            }
            None => None,
        };
        Ok((per, scope))
    }

    fn trigger(&mut self, t: &ast::Trigger) -> Run<TriggerIr> {
        let (per, mut scope) = self.per_scope(t.per.as_ref(), t.span.get())?;
        if t.on.event != "emptied" {
            return Err(fault(
                ErrorCode::E2002,
                t.on.span.get(),
                format!(
                    "unknown event `{}`: v0 triggers take `emptied(<zone>)`",
                    t.on.event
                ),
            ));
        }
        let zref = &t.on.zone;
        let Some(Global::Zone(zone)) = self.globals.get(&zref.zone).copied() else {
            return Err(fault(
                ErrorCode::E2003,
                zref.span.get(),
                format!("unknown zone `{}`", zref.zone),
            ));
        };
        let zone_per = self.zones.get(zone as usize).and_then(|z| z.per);
        let zone_key = match (&zref.key, zone_per) {
            (None, None) => EmptiedKey::None,
            (Some(Expr::Name { name, .. }), Some(_)) if t.per.as_deref() == Some(name.as_str()) => {
                EmptiedKey::PerKey
            }
            (Some(k), Some(_)) => match self.expr(k, &mut Scope::default(), CONSTANT, 0) {
                Ok(e) => EmptiedKey::Const(e),
                Err(_) => {
                    return Err(fault(
                        ErrorCode::E2038,
                        k.span(),
                        format!(
                            "`emptied` needs a fixed instance of `{}`: a constant key or the trigger's `per` key",
                            zref.zone
                        ),
                    ));
                }
            },
            _ => {
                return Err(fault(
                    ErrorCode::E2009,
                    zref.span.get(),
                    key_help(&zref.zone, zone_per.is_some()),
                ));
            }
        };
        let when = match &t.when {
            Some(e) => Some(self.expr(e, &mut scope, RUN_ACTOR, 1)?),
            None => None,
        };
        let effect = self.block(&t.effect, &mut scope, RUN_ACTOR, Block::Any, 1)?;
        Ok(TriggerIr {
            name: t.name.clone(),
            per,
            zone,
            zone_key,
            when,
            effect,
            slots: scope.max,
            span: t.span.get(),
        })
    }

    fn condition(&mut self, k: &ast::Condition) -> Run<ConditionIr> {
        let (per, mut scope) = self.per_scope(k.per.as_ref(), k.span.get())?;
        let when = self.expr(&k.when, &mut scope, RUN_ACTOR, 1)?;
        let o = &k.outcome;
        let outcome = match (o.kind.as_str(), &o.player) {
            ("win", Some(p)) => OutcomeIr::Win(self.expr(p, &mut scope, RUN_ACTOR, 1)?),
            ("lose", Some(p)) => OutcomeIr::Lose(self.expr(p, &mut scope, RUN_ACTOR, 1)?),
            ("draw", None) => OutcomeIr::Draw,
            ("by_score", None) => OutcomeIr::ByScore,
            ("win" | "lose" | "draw" | "by_score", _) => {
                return Err(fault(
                    ErrorCode::E2009,
                    o.span.get(),
                    "`win` and `lose` take a player, `draw` and `by_score` take nothing",
                ));
            }
            (other, _) => {
                return Err(fault(
                    ErrorCode::E2002,
                    o.span.get(),
                    format!(
                        "unknown outcome `{other}`: use `win(p)`, `lose(p)`, `draw` or `by_score`"
                    ),
                ));
            }
        };
        Ok(ConditionIr {
            name: k.name.clone(),
            per,
            when,
            outcome,
            slots: scope.max,
        })
    }

    /// Declares a local name (section 6.2): it must not hide a global, a
    /// predeclared name or a visible local (`E2007`).
    fn local(&self, scope: &mut Scope, name: &str, span: Span) -> Run<u32> {
        if self.globals.contains_key(name)
            || PREDECLARED.contains(&name)
            || name == "players"
            || scope.lookup(name).is_some()
        {
            return Err(fault(
                ErrorCode::E2007,
                span,
                format!("local name `{name}` hides another name"),
            ));
        }
        Ok(scope.push(name))
    }

    fn body(&mut self, stmts: &[Stmt], mut scope: Scope, cx: Cx, block: Block) -> Run<Body> {
        let stmts = self.block(stmts, &mut scope, cx, block, 1)?;
        Ok(Body {
            stmts,
            slots: scope.max,
        })
    }

    fn block(
        &mut self,
        stmts: &[Stmt],
        scope: &mut Scope,
        cx: Cx,
        block: Block,
        depth: u32,
    ) -> Run<Vec<St>> {
        let mark = scope.mark();
        let mut out = Vec::new();
        for s in stmts {
            out.push(self.stmt(s, scope, cx, block, depth)?);
        }
        scope.reset(mark);
        Ok(out)
    }

    fn stmt(&mut self, s: &Stmt, scope: &mut Scope, cx: Cx, block: Block, depth: u32) -> Run<St> {
        let depth = deeper(depth, stmt_span(s))?;
        let not_in = |what: &str, span: Span| -> Run<()> {
            match block {
                Block::Cost => Err(fault(
                    ErrorCode::E2021,
                    span,
                    format!(
                        "`{what}` is not allowed in `cost`: it takes only `move` and counter assignments"
                    ),
                )),
                Block::Final if matches!(what, "deal" | "shuffle" | "roll") => Err(fault(
                    ErrorCode::E2021,
                    span,
                    format!("`{what}` is not allowed in `final`"),
                )),
                _ => Ok(()),
            }
        };
        match s {
            Stmt::Move(m) => {
                if block == Block::Final {
                    return Err(fault(
                        ErrorCode::E2021,
                        m.span.get(),
                        "`move` is not allowed in `final`",
                    ));
                }
                let amount = self.amount(&m.amount, scope, cx, depth)?;
                let from = self.zone_ref(&m.from, scope, cx, depth)?;
                let to = self.zone_ref(&m.to, scope, cx, depth)?;
                if m.bottom {
                    self.need_ordered(to.zone, to.span, "`to bottom of`")?;
                }
                Ok(St {
                    kind: StKind::Move {
                        amount,
                        from,
                        to,
                        bottom: m.bottom,
                    },
                    span: m.span.get(),
                })
            }
            Stmt::Deal(d) => {
                not_in("deal", d.span.get())?;
                let amount = self.amount(&d.amount, scope, cx, depth)?;
                let from = self.zone_ref(&d.from, scope, cx, depth)?;
                let to = match self.globals.get(&d.to).copied() {
                    Some(Global::Zone(z))
                        if self.zones.get(z as usize).and_then(|x| x.per)
                            == Some(KeyTy::Player) =>
                    {
                        z
                    }
                    Some(Global::Zone(_)) => {
                        return Err(fault(
                            ErrorCode::E2022,
                            d.span.get(),
                            format!("`deal` target `{}` is not a `per player` zone", d.to),
                        ));
                    }
                    _ => {
                        return Err(fault(
                            ErrorCode::E2003,
                            d.span.get(),
                            format!("unknown zone `{}`", d.to),
                        ));
                    }
                };
                if from.zone == to {
                    return Err(fault(
                        ErrorCode::E2039,
                        d.span.get(),
                        format!("`deal` from an instance of its target zone `{}`", d.to),
                    ));
                }
                Ok(St {
                    kind: StKind::Deal { amount, from, to },
                    span: d.span.get(),
                })
            }
            Stmt::Shuffle(sh) => {
                not_in("shuffle", sh.span.get())?;
                let zone = self.zone_ref(&sh.zone, scope, cx, depth)?;
                self.need_ordered(zone.zone, zone.span, "`shuffle`")?;
                Ok(St {
                    kind: StKind::Shuffle(zone),
                    span: sh.span.get(),
                })
            }
            Stmt::Let(l) => {
                not_in("let", l.span.get())?;
                let value = self.expr(&l.value, scope, cx, depth)?;
                let slot = self.local(scope, &l.name, l.span.get())?;
                Ok(St {
                    kind: StKind::Let { slot, value },
                    span: l.span.get(),
                })
            }
            Stmt::LetRoll(l) => {
                not_in("roll", l.span.get())?;
                let min = self.expr(&l.min, scope, cx, depth)?;
                let max = self.expr(&l.max, scope, cx, depth)?;
                let slot = self.local(scope, &l.name, l.span.get())?;
                Ok(St {
                    kind: StKind::Roll { slot, min, max },
                    span: l.span.get(),
                })
            }
            Stmt::Assign(a) => {
                let t = &a.target;
                if scope.lookup(&t.name).is_some() {
                    return Err(fault(
                        ErrorCode::E2020,
                        t.span.get(),
                        format!(
                            "`{}` is a local name; only counters can be assigned",
                            t.name
                        ),
                    ));
                }
                let Some(Global::Counter(counter)) = self.globals.get(&t.name).copied() else {
                    return Err(fault(
                        ErrorCode::E2020,
                        t.span.get(),
                        format!(
                            "`{}` is not a counter; only counters can be assigned",
                            t.name
                        ),
                    ));
                };
                let per = self.counter_per.get(counter as usize).copied().flatten();
                if per.is_some() != t.key.is_some() {
                    return Err(fault(
                        ErrorCode::E2009,
                        t.span.get(),
                        key_help(&t.name, per.is_some()),
                    ));
                }
                let key = match &t.key {
                    Some(k) => Some(self.expr(k, scope, cx, depth)?),
                    None => None,
                };
                let value = self.expr(&a.value, scope, cx, depth)?;
                let op = match a.op {
                    AstAssignOp::Set => AssignOp::Set,
                    AstAssignOp::Add => AssignOp::Add,
                    AstAssignOp::Sub => AssignOp::Sub,
                };
                Ok(St {
                    kind: StKind::Assign {
                        counter,
                        key,
                        op,
                        value,
                    },
                    span: a.span.get(),
                })
            }
            Stmt::If(i) => {
                not_in("if", i.span.get())?;
                let mut branches = Vec::new();
                for b in &i.branches {
                    let cond = self.expr(&b.cond, scope, cx, depth)?;
                    let body = self.block(&b.body, scope, cx, block, depth)?;
                    branches.push((cond, body));
                }
                let otherwise = match &i.else_branch {
                    Some(e) => Some(self.block(&e.body, scope, cx, block, depth)?),
                    None => None,
                };
                Ok(St {
                    kind: StKind::If {
                        branches,
                        otherwise,
                    },
                    span: i.span.get(),
                })
            }
            Stmt::For(f) => {
                not_in("for", f.span.get())?;
                let over = self.set(&f.over, scope, cx, depth)?;
                let mark = scope.mark();
                let slot = self.local(scope, &f.var, f.span.get())?;
                let body = self.block(&f.body, scope, cx, block, depth)?;
                scope.reset(mark);
                Ok(St {
                    kind: StKind::For { slot, over, body },
                    span: f.span.get(),
                })
            }
        }
    }

    fn amount(&mut self, a: &Amount, scope: &mut Scope, cx: Cx, depth: u32) -> Run<Option<Ex>> {
        match a {
            Amount::All => Ok(None),
            Amount::Expr(e) => Ok(Some(self.expr(e, scope, cx, depth)?)),
        }
    }

    fn need_ordered(&self, zone: u32, span: Span, what: &str) -> Run<()> {
        match self.zones.get(zone as usize) {
            Some(z) if z.ordered => Ok(()),
            Some(z) => Err(fault(
                ErrorCode::E2016,
                span,
                format!(
                    "{what} needs an ordered zone: add `ordered: true` to `{}`",
                    z.name
                ),
            )),
            None => Err(fault(ErrorCode::E2003, span, "unknown zone")),
        }
    }

    fn zone_ref(
        &mut self,
        z: &ast::ZoneRef,
        scope: &mut Scope,
        cx: Cx,
        depth: u32,
    ) -> Run<ZoneRefIr> {
        let span = z.span.get();
        if scope.lookup(&z.zone).is_some() {
            return Err(fault(
                ErrorCode::E2003,
                span,
                format!("`{}` is a local name, not a zone", z.zone),
            ));
        }
        let Some(Global::Zone(zone)) = self.globals.get(&z.zone).copied() else {
            return Err(fault(
                ErrorCode::E2003,
                span,
                format!("unknown zone `{}`", z.zone),
            ));
        };
        let per = self.zones.get(zone as usize).and_then(|x| x.per);
        if per.is_some() != z.key.is_some() {
            return Err(fault(
                ErrorCode::E2009,
                span,
                key_help(&z.zone, per.is_some()),
            ));
        }
        let key = match &z.key {
            Some(k) => Some(Box::new(self.expr(k, scope, cx, depth)?)),
            None => None,
        };
        Ok(ZoneRefIr { zone, key, span })
    }

    /// A zone reference written as an expression: `z` or `z(k)`.
    fn zone_of_expr(
        &mut self,
        e: &Expr,
        scope: &mut Scope,
        cx: Cx,
        depth: u32,
    ) -> Option<Run<ZoneRefIr>> {
        let (zone, key, span) = match e {
            Expr::Name { name, span } => (name, None, span.get()),
            Expr::Call { callee, args, span } => match args.as_slice() {
                [k] => (callee, Some(k), span.get()),
                _ => (callee, None, span.get()),
            },
            Expr::Paren { expr, .. } => return self.zone_of_expr(expr, scope, cx, depth),
            _ => return None,
        };
        if scope.lookup(zone).is_some() || !matches!(self.globals.get(zone), Some(Global::Zone(_)))
        {
            return None;
        }
        if let Expr::Call { args, .. } = e
            && args.len() > 1
        {
            return Some(Err(fault(
                ErrorCode::E2009,
                span,
                format!("zone `{zone}` takes one key"),
            )));
        }
        let r = ast::ZoneRef {
            zone: zone.clone(),
            key: key.cloned(),
            span: span.into(),
        };
        Some(self.zone_ref(&r, scope, cx, depth))
    }

    fn set(&mut self, e: &Expr, scope: &mut Scope, cx: Cx, depth: u32) -> Run<SetEx> {
        let depth = deeper(depth, e.span())?;
        let span = e.span();
        let kind = match e {
            Expr::Paren { expr, .. } => return self.set(expr, scope, cx, depth),
            Expr::Name { name, .. } if scope.lookup(name).is_some() => {
                return Err(fault(
                    ErrorCode::E2008,
                    span,
                    format!("`{name}` is a value here, not a set"),
                ));
            }
            Expr::Name { name, .. } if name == "players" => SetKind::Players,
            Expr::Name { name, .. } => match self.globals.get(name).copied() {
                Some(Global::SymType(t)) => SetKind::Type(KeyTy::Sym(t)),
                Some(Global::CellType(g)) => SetKind::Type(KeyTy::Cell(g)),
                _ if name == "player" => {
                    return Err(fault(
                        ErrorCode::E2008,
                        span,
                        "`player` is a type, not a set: all players are written `players`",
                    ));
                }
                None => {
                    return Err(fault(
                        ErrorCode::E2002,
                        span,
                        format!("unknown name `{name}`"),
                    ));
                }
                _ => {
                    return Err(fault(
                        ErrorCode::E2008,
                        span,
                        format!(
                            "`{name}` is not a set: use `players`, a type name, `A to B` or `neighbors(x)`"
                        ),
                    ));
                }
            },
            Expr::Range { min, max, .. } => SetKind::Range(
                Box::new(self.expr(min, scope, cx, depth)?),
                Box::new(self.expr(max, scope, cx, depth)?),
            ),
            Expr::Call { callee, args, .. } if callee == "neighbors" => match args.as_slice() {
                [x] => SetKind::Neighbors(Box::new(self.expr(x, scope, cx, depth)?)),
                _ => {
                    return Err(fault(
                        ErrorCode::E2009,
                        span,
                        "`neighbors` takes one node or cell",
                    ));
                }
            },
            _ => {
                return Err(fault(
                    ErrorCode::E2008,
                    span,
                    "not a set: use `players`, a type name, `A to B` or `neighbors(x)`",
                ));
            }
        };
        Ok(SetEx { kind, span })
    }

    fn expr(&mut self, e: &Expr, scope: &mut Scope, cx: Cx, depth: u32) -> Run<Ex> {
        let depth = deeper(depth, e.span())?;
        let span = e.span();
        let not_const = |what: &str| {
            fault(
                ErrorCode::E2013,
                span,
                format!(
                    "{what} is not a constant: use only literals, params, `count(players)` and arithmetic here"
                ),
            )
        };
        let kind = match e {
            Expr::Int { value, .. } => ExKind::Lit(Value::Int(*value)),
            Expr::Bool { value, .. } => ExKind::Lit(Value::Bool(*value)),
            Expr::Paren { expr, .. } => return self.expr(expr, scope, cx, depth),
            Expr::Name { name, .. } => self.name(name, span, scope, cx)?,
            Expr::Unary { op, operand, .. } => {
                let x = Box::new(self.expr(operand, scope, cx, depth)?);
                match op {
                    UnaryOp::Neg => ExKind::Neg(x),
                    UnaryOp::Not => ExKind::Not(x),
                }
            }
            Expr::Binary {
                op, left, right, ..
            } => {
                let l = Box::new(self.expr(left, scope, cx, depth)?);
                let r = Box::new(self.expr(right, scope, cx, depth)?);
                let op = match op {
                    BinaryOp::And => {
                        return Ok(Ex {
                            kind: ExKind::And(l, r),
                            span,
                        });
                    }
                    BinaryOp::Or => {
                        return Ok(Ex {
                            kind: ExKind::Or(l, r),
                            span,
                        });
                    }
                    BinaryOp::Eq => BinOp::Eq,
                    BinaryOp::Ne => BinOp::Ne,
                    BinaryOp::Lt => BinOp::Lt,
                    BinaryOp::Le => BinOp::Le,
                    BinaryOp::Gt => BinOp::Gt,
                    BinaryOp::Ge => BinOp::Ge,
                    BinaryOp::Add => BinOp::Add,
                    BinaryOp::Sub => BinOp::Sub,
                    BinaryOp::Mul => BinOp::Mul,
                    BinaryOp::Div => BinOp::Div,
                    BinaryOp::Mod => BinOp::Mod,
                };
                ExKind::Binary {
                    op,
                    left: l,
                    right: r,
                }
            }
            Expr::InRange {
                value, min, max, ..
            } => ExKind::InRange {
                value: Box::new(self.expr(value, scope, cx, depth)?),
                min: Box::new(self.expr(min, scope, cx, depth)?),
                max: Box::new(self.expr(max, scope, cx, depth)?),
            },
            Expr::Range { .. } => {
                return Err(fault(
                    ErrorCode::E2008,
                    span,
                    "a range `A to B` is a set, not a value",
                ));
            }
            Expr::Attr { object, attr, .. } => {
                if cx.constant {
                    return Err(not_const("a field access"));
                }
                let object = Box::new(self.expr(object, scope, cx, depth)?);
                let special = match attr.as_str() {
                    "a" => Some(SpecialAttr::A),
                    "b" => Some(SpecialAttr::B),
                    "x" => Some(SpecialAttr::X),
                    "y" => Some(SpecialAttr::Y),
                    _ => None,
                };
                let name = self.attr(attr);
                ExKind::Attr {
                    object,
                    name,
                    special,
                }
            }
            Expr::Comprehension {
                callee,
                body,
                var,
                over,
                ..
            } => {
                if cx.constant {
                    return Err(not_const(&format!("`{callee}(...)`")));
                }
                let fold = match callee.as_str() {
                    "all" => Fold::All,
                    "any" => Fold::Any,
                    "sum" => Fold::Sum,
                    "count" => {
                        return Err(fault(
                            ErrorCode::E2009,
                            span,
                            "`count(x for x in s)` counts a whole set: write `count(s)`",
                        ));
                    }
                    other => {
                        return Err(fault(
                            ErrorCode::E2002,
                            span,
                            format!("unknown function `{other}`"),
                        ));
                    }
                };
                let over = Box::new(self.set(over, scope, cx, depth)?);
                let mark = scope.mark();
                let slot = self.local(scope, var, span)?;
                let body = Box::new(self.expr(body, scope, cx, depth)?);
                scope.reset(mark);
                ExKind::Fold {
                    fold,
                    slot,
                    over,
                    body,
                }
            }
            Expr::Call { callee, args, .. } => self.call(callee, args, span, scope, cx, depth)?,
        };
        Ok(Ex { kind, span })
    }

    fn name(&mut self, name: &str, span: Span, scope: &Scope, cx: Cx) -> Run<ExKind> {
        if let Some(slot) = scope.lookup(name) {
            return Ok(ExKind::Local(slot));
        }
        let not_const = || {
            fault(
                ErrorCode::E2013,
                span,
                format!(
                    "`{name}` is not a constant: use only literals, params, `count(players)` and arithmetic here"
                ),
            )
        };
        match name {
            "actor" if cx.constant => return Err(not_const()),
            "actor" if !cx.actor => {
                return Err(fault(
                    ErrorCode::E2012,
                    span,
                    "`actor` is not available here: loop over `players`, or move the rule into an action, a trigger or an end condition",
                ));
            }
            "actor" => return Ok(ExKind::Actor),
            "turns" if cx.constant => return Err(not_const()),
            "turns" => return Ok(ExKind::Turns),
            "players" => {
                return Err(fault(
                    ErrorCode::E2008,
                    span,
                    "`players` is a set, not a value: use it in `for`, a comprehension or `count(players)`",
                ));
            }
            _ => {}
        }
        match self.globals.get(name).copied() {
            Some(Global::Param(i)) => Ok(ExKind::Param(i)),
            Some(Global::SymValue(ty, idx)) => Ok(ExKind::Lit(Value::Sym { ty, idx })),
            Some(Global::Counter(_)) if cx.constant => Err(not_const()),
            Some(Global::Counter(i)) => {
                if self
                    .counter_per
                    .get(i as usize)
                    .copied()
                    .flatten()
                    .is_some()
                {
                    return Err(fault(ErrorCode::E2009, span, key_help(name, true)));
                }
                Ok(ExKind::Counter {
                    counter: i,
                    key: None,
                })
            }
            Some(Global::Zone(_)) => Err(fault(
                ErrorCode::E2008,
                span,
                format!("zone `{name}` is not a value: use `count({name})` or `top({name})`"),
            )),
            Some(_) => Err(fault(
                ErrorCode::E2008,
                span,
                format!("`{name}` is not a value"),
            )),
            None => Err(fault(
                ErrorCode::E2002,
                span,
                format!("unknown name `{name}`"),
            )),
        }
    }

    fn call(
        &mut self,
        callee: &str,
        args: &[Expr],
        span: Span,
        scope: &mut Scope,
        cx: Cx,
        depth: u32,
    ) -> Run<ExKind> {
        let arity = |n: usize, what: &str| -> Run<()> {
            if args.len() == n {
                Ok(())
            } else {
                Err(fault(
                    ErrorCode::E2009,
                    span,
                    format!("`{callee}` takes {what}"),
                ))
            }
        };
        let not_const = || {
            fault(
                ErrorCode::E2013,
                span,
                format!(
                    "`{callee}(...)` is not a constant: use only literals, params, `count(players)` and arithmetic here"
                ),
            )
        };
        if scope.lookup(callee).is_some() {
            return Err(fault(
                ErrorCode::E2009,
                span,
                format!("`{callee}` is a local name, not a function"),
            ));
        }
        match callee {
            "count" => {
                arity(1, "one zone or set")?;
                let Some(arg) = args.first() else {
                    return Err(not_const());
                };
                if let Expr::Name { name, .. } = strip_paren(arg)
                    && name == "players"
                    && scope.lookup("players").is_none()
                {
                    return Ok(ExKind::PlayerCount);
                }
                if cx.constant {
                    return Err(not_const());
                }
                if let Some(z) = self.zone_of_expr(arg, scope, cx, depth) {
                    return Ok(ExKind::Count(z?));
                }
                // `count(pools)` with an unknown name is most likely a
                // misspelt zone.
                if let Expr::Name { name, span }
                | Expr::Call {
                    callee: name, span, ..
                } = strip_paren(arg)
                    && name != "players"
                    && name != "neighbors"
                    && scope.lookup(name).is_none()
                    && !self.globals.contains_key(name)
                {
                    return Err(fault(
                        ErrorCode::E2003,
                        span.get(),
                        format!("unknown zone `{name}`"),
                    ));
                }
                return Ok(ExKind::CountSet(Box::new(self.set(arg, scope, cx, depth)?)));
            }
            "min" | "max" => {
                arity(2, "two `int` values")?;
                let (Some(a), Some(b)) = (args.first(), args.get(1)) else {
                    return Err(not_const());
                };
                let a = Box::new(self.expr(a, scope, cx, depth)?);
                let b = Box::new(self.expr(b, scope, cx, depth)?);
                return Ok(if callee == "min" {
                    ExKind::Min(a, b)
                } else {
                    ExKind::Max(a, b)
                });
            }
            _ => {}
        }
        if cx.constant {
            return Err(not_const());
        }
        match callee {
            "top" => {
                arity(1, "one ordered zone")?;
                let Some(arg) = args.first() else {
                    return Err(not_const());
                };
                let Some(z) = self.zone_of_expr(arg, scope, cx, depth) else {
                    return Err(fault(
                        ErrorCode::E2009,
                        span,
                        "`top` takes one ordered zone",
                    ));
                };
                let z = z?;
                self.need_ordered(z.zone, span, "`top`")?;
                Ok(ExKind::Top(z))
            }
            "next" | "seat" => {
                arity(1, "one player")?;
                let Some(arg) = args.first() else {
                    return Err(not_const());
                };
                let p = Box::new(self.expr(arg, scope, cx, depth)?);
                Ok(if callee == "next" {
                    ExKind::Next(p)
                } else {
                    ExKind::Seat(p)
                })
            }
            "adjacent" => {
                arity(2, "two nodes or two cells")?;
                let (Some(a), Some(b)) = (args.first(), args.get(1)) else {
                    return Err(not_const());
                };
                Ok(ExKind::Adjacent(
                    Box::new(self.expr(a, scope, cx, depth)?),
                    Box::new(self.expr(b, scope, cx, depth)?),
                ))
            }
            "neighbors" => Err(fault(
                ErrorCode::E2008,
                span,
                "`neighbors(x)` is a set, not a value",
            )),
            _ => match self.globals.get(callee).copied() {
                Some(Global::Counter(i)) => {
                    let per = self.counter_per.get(i as usize).copied().flatten();
                    match (per, args) {
                        (Some(_), [k]) => Ok(ExKind::Counter {
                            counter: i,
                            key: Some(Box::new(self.expr(k, scope, cx, depth)?)),
                        }),
                        _ => Err(fault(
                            ErrorCode::E2009,
                            span,
                            key_help(callee, per.is_some()),
                        )),
                    }
                }
                Some(Global::CellType(grid)) => match args {
                    [x, y] => Ok(ExKind::Cell {
                        grid,
                        x: Box::new(self.expr(x, scope, cx, depth)?),
                        y: Box::new(self.expr(y, scope, cx, depth)?),
                    }),
                    _ => Err(fault(
                        ErrorCode::E2009,
                        span,
                        format!("`{callee}` takes two coordinates: `{callee}(x, y)`"),
                    )),
                },
                Some(Global::Zone(_)) => Err(fault(
                    ErrorCode::E2008,
                    span,
                    format!("zone `{callee}` is not a value: use `count(...)` or `top(...)`"),
                )),
                Some(_) => Err(fault(
                    ErrorCode::E2009,
                    span,
                    format!("`{callee}` cannot be called"),
                )),
                None => Err(fault(
                    ErrorCode::E2002,
                    span,
                    format!("unknown function `{callee}`"),
                )),
            },
        }
    }
}

fn strip_paren(e: &Expr) -> &Expr {
    match e {
        Expr::Paren { expr, .. } => strip_paren(expr),
        other => other,
    }
}

fn key_help(name: &str, keyed: bool) -> String {
    if keyed {
        format!("`{name}` has `per`: write `{name}(<key>)`")
    } else {
        format!("`{name}` has no `per`: write `{name}` without a key")
    }
}

fn stmt_span(s: &Stmt) -> Span {
    match s {
        Stmt::Move(x) => x.span.get(),
        Stmt::Deal(x) => x.span.get(),
        Stmt::Shuffle(x) => x.span.get(),
        Stmt::Let(x) => x.span.get(),
        Stmt::LetRoll(x) => x.span.get(),
        Stmt::Assign(x) => x.span.get(),
        Stmt::If(x) => x.span.get(),
        Stmt::For(x) => x.span.get(),
    }
}

fn deeper(depth: u32, span: Span) -> Run<u32> {
    let d = depth.saturating_add(1);
    if d > MAX_NESTING {
        return Err(fault(
            ErrorCode::E1038,
            span,
            format!("blocks or expressions nested more than {MAX_NESTING} levels deep"),
        ));
    }
    Ok(d)
}

/// A param bound or default: an integer literal, possibly negated.
fn literal_int(e: &Expr) -> Run<i64> {
    match e {
        Expr::Int { value, .. } => Ok(*value),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
            ..
        } => match operand.as_ref() {
            Expr::Int { value, .. } => Ok(value.checked_neg().unwrap_or(i64::MIN)),
            other => Err(fault(
                ErrorCode::E2013,
                other.span(),
                "param types and defaults are integer literals",
            )),
        },
        other => Err(fault(
            ErrorCode::E2013,
            other.span(),
            "param types and defaults are literals",
        )),
    }
}

/// The largest magnitude of a bound or default (section 7.2): 2^53 − 1.
pub(crate) const LIMIT_53: i64 = 9_007_199_254_740_991;

pub(crate) fn within_53(v: i64) -> bool {
    (-LIMIT_53..=LIMIT_53).contains(&v)
}

fn placeholder() -> Ex {
    Ex {
        kind: ExKind::Lit(Value::Int(0)),
        span: Span::default(),
    }
}
