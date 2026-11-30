//! The namespace of a game (section 6.1) and its types (section 6.3).

use crate::ast::{Board, Component, Type};
use crate::diagnostic::{Code, Diagnostic};
use crate::span::Span;
use crate::suggest;

use super::Validator;

/// Names the language defines in every game (section 3.7).
pub(crate) const PREDECLARED: [&str; 17] = [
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

/// The static type of a value (section 6.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ty {
    Int,
    Bool,
    Enum(String),
    Player,
    Node(String),
    Edge(String),
    Cell(String),
    /// A component, with the zone it was taken from when it is known.
    Component(Option<String>),
    /// The type of an expression with an error already reported: it fits
    /// everywhere, so one mistake gives one diagnostic.
    Error,
}

impl Ty {
    /// The type as written in messages: `int`, `bool`, `player`, the name
    /// of an enum, node, edge or cell type, `component`.
    pub(crate) fn show(&self) -> String {
        match self {
            Ty::Int => "int".into(),
            Ty::Bool => "bool".into(),
            Ty::Player => "player".into(),
            Ty::Enum(n) | Ty::Node(n) | Ty::Edge(n) | Ty::Cell(n) => n.clone(),
            Ty::Component(_) => "component".into(),
            Ty::Error => "unknown".into(),
        }
    }

    /// Two types fit when they are equal or one of them is an error.
    pub(crate) fn fits(&self, other: &Ty) -> bool {
        match (self, other) {
            (Ty::Error, _) | (_, Ty::Error) => true,
            (Ty::Component(_), Ty::Component(_)) => true,
            _ => self == other,
        }
    }
}

/// What a global name is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sym {
    Game,
    Param(Ty),
    Enum,
    EnumValue(String),
    Token,
    Card,
    Counter(Option<String>),
    Graph,
    NodeType(String),
    NodeValue(String),
    EdgeType(String),
    EdgeValue(String),
    Grid,
    CellType(String),
    Zone(ZoneInfo),
    Step,
    Action,
    Trigger,
    Condition,
    Invariant,
    Goal,
}

impl Sym {
    /// The kind of declaration, as in "action `take`".
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Sym::Game => "game",
            Sym::Param(_) => "param",
            Sym::Enum => "enum",
            Sym::EnumValue(_) => "enum value",
            Sym::Token => "token",
            Sym::Card => "card",
            Sym::Counter(_) => "counter",
            Sym::Graph => "graph",
            Sym::NodeType(_) => "node type",
            Sym::NodeValue(_) => "node",
            Sym::EdgeType(_) => "edge type",
            Sym::EdgeValue(_) => "edge",
            Sym::Grid => "grid",
            Sym::CellType(_) => "cell type",
            Sym::Zone(_) => "zone",
            Sym::Step => "step",
            Sym::Action => "action",
            Sym::Trigger => "trigger",
            Sym::Condition => "condition",
            Sym::Invariant => "invariant",
            Sym::Goal => "goal",
        }
    }

    /// The type this name stands for, if it names a finite type.
    pub(crate) fn as_type(&self, name: &str) -> Option<Ty> {
        match self {
            Sym::Enum => Some(Ty::Enum(name.to_owned())),
            Sym::NodeType(_) => Some(Ty::Node(name.to_owned())),
            Sym::EdgeType(_) => Some(Ty::Edge(name.to_owned())),
            Sym::CellType(_) => Some(Ty::Cell(name.to_owned())),
            _ => None,
        }
    }
}

/// A zone declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ZoneInfo {
    pub(crate) per: Option<String>,
    pub(crate) ordered: bool,
    /// The whole declaration.
    pub(crate) span: Span,
}

/// A global name and where it is declared.
#[derive(Clone, Debug)]
pub(crate) struct Decl {
    pub(crate) sym: Sym,
    /// Line of the declaration, 0 when unknown.
    pub(crate) line: u32,
}

impl Validator<'_> {
    /// Section 6.1: every global name once, no predeclared name (`E2006`).
    pub(super) fn collect_symbols(&mut self) {
        let p = self.p;
        if let Some(game) = &p.game {
            self.declare(&game.name, Sym::Game, game.span.get());
        }
        for param in &p.params {
            let ty = match param.ty {
                Type::BoolType { .. } => Ty::Bool,
                _ => Ty::Int,
            };
            self.declare(&param.name, Sym::Param(ty), param.span.get());
        }
        for component in &p.components {
            match component {
                Component::Enum(e) => {
                    self.declare(&e.name, Sym::Enum, e.span.get());
                    for (i, value) in e.values.iter().enumerate() {
                        let nth = usize::from(value == &e.name).saturating_add(
                            e.values.iter().take(i).filter(|v| *v == value).count(),
                        );
                        let span = self
                            .loc
                            .word(e.span.get(), value, nth)
                            .unwrap_or(e.span.get());
                        self.declare_at(value, Sym::EnumValue(e.name.clone()), span);
                    }
                }
                Component::Token(t) => self.declare(&t.name, Sym::Token, t.span.get()),
                Component::Card(c) => self.declare(&c.name, Sym::Card, c.span.get()),
                Component::Counter(c) => {
                    self.declare(&c.name, Sym::Counter(c.per.clone()), c.span.get());
                }
            }
        }
        for board in &p.board {
            match board {
                Board::Graph(g) => {
                    self.declare(&g.name, Sym::Graph, g.span.get());
                    for node in &g.nodes {
                        self.declare(&node.name, Sym::NodeType(g.name.clone()), node.span.get());
                        for value in &node.values {
                            let span = self
                                .loc
                                .word(node.span.get(), value, 0)
                                .unwrap_or(node.span.get());
                            self.declare_at(value, Sym::NodeValue(node.name.clone()), span);
                        }
                    }
                    for edge_type in &g.edges {
                        self.declare(
                            &edge_type.name,
                            Sym::EdgeType(g.name.clone()),
                            edge_type.span.get(),
                        );
                        for edge in &edge_type.edges {
                            self.declare(
                                &edge.name,
                                Sym::EdgeValue(edge_type.name.clone()),
                                edge.span.get(),
                            );
                        }
                    }
                }
                Board::Grid(g) => {
                    self.declare(&g.name, Sym::Grid, g.span.get());
                    let span = self
                        .loc
                        .word(g.span.get(), &g.cell, 0)
                        .unwrap_or(g.span.get());
                    self.declare_at(&g.cell, Sym::CellType(g.name.clone()), span);
                }
            }
        }
        for zone in &p.zones {
            let info = ZoneInfo {
                per: zone.per.clone(),
                ordered: zone.ordered,
                span: zone.span.get(),
            };
            self.declare(&zone.name, Sym::Zone(info), zone.span.get());
        }
        if let Some(turn) = &p.turn {
            for step in &turn.steps {
                self.declare(&step.name, Sym::Step, step.span.get());
            }
        }
        for action in &p.actions {
            self.declare(&action.name, Sym::Action, action.span.get());
        }
        for trigger in &p.triggers {
            self.declare(&trigger.name, Sym::Trigger, trigger.span.get());
        }
        for condition in &p.end {
            self.declare(&condition.name, Sym::Condition, condition.span.get());
        }
        for invariant in &p.invariants {
            self.declare(&invariant.name, Sym::Invariant, invariant.span.get());
        }
        for goal in &p.goals {
            self.declare(&goal.name, Sym::Goal, goal.span.get());
        }
        self.collect_fields();
    }

    /// Declares `name`, found inside the declaration at `decl`.
    fn declare(&mut self, name: &str, sym: Sym, decl: Span) {
        let span = self.loc.name_or(decl, name);
        self.declare_at(name, sym, span);
    }

    fn declare_at(&mut self, name: &str, sym: Sym, span: Span) {
        if PREDECLARED.contains(&name) {
            let example = format!("{name}_{}", sym.kind().replace(' ', "_"));
            self.push(
                Diagnostic::new(Code::E2006, span, format!("`{name}` is a predeclared name"))
                    .label("a name of the language")
                    .help(format!(
                        "`{name}` is a name of the language, pick another one, for example `{example}`"
                    )),
            );
            return;
        }
        if let Some(first) = self.syms.get(name) {
            let line = first.line;
            let kind = first.sym.kind();
            let mut d = Diagnostic::new(Code::E2006, span, format!("`{name}` is declared twice"))
                .label(format!("second `{name}`"));
            d = if line > 0 {
                d.note(format!("{kind} `{name}` is declared at line {line}"))
                    .help(format!(
                        "rename one of them, all names of a game share one namespace (declared at line {line})"
                    ))
            } else {
                d.help("rename one of them, all names of a game share one namespace")
            };
            self.push(d);
            return;
        }
        self.syms.insert(
            name.to_owned(),
            Decl {
                sym,
                line: span.line,
            },
        );
    }

    /// The fields of every card kind with their types (`E2005`, `E2006`).
    fn collect_fields(&mut self) {
        let p = self.p;
        for component in &p.components {
            let Component::Card(card) = component else {
                continue;
            };
            let mut fields: Vec<(String, Ty)> = Vec::new();
            for field in &card.fields {
                let ty = self.type_of(&field.ty);
                if ty == Ty::Player {
                    self.push(
                        Diagnostic::new(
                            Code::E2008,
                            type_span(&field.ty),
                            format!("card field `{}` cannot be a `player`", field.name),
                        )
                        .label("players are not part of a card")
                        .help(
                            "use `int A to B`, `bool` or a declared enum, node, edge or cell type",
                        ),
                    );
                }
                if fields.iter().any(|(n, _)| n == &field.name) {
                    let span = Validator::head(field.span.get(), &field.name);
                    self.push(
                        Diagnostic::new(
                            Code::E2006,
                            span,
                            format!(
                                "field `{}` is declared twice in card `{}`",
                                field.name, card.name
                            ),
                        )
                        .help("rename one of the two fields"),
                    );
                    continue;
                }
                fields.push((field.name.clone(), ty));
            }
            self.fields.insert(card.name.clone(), fields);
        }
    }

    /// The type a type expression stands for (`E2005` for an unknown one).
    pub(super) fn type_of(&mut self, ty: &Type) -> Ty {
        match ty {
            Type::IntType { .. } => Ty::Int,
            Type::BoolType { .. } => Ty::Bool,
            Type::NamedType { name, span } => {
                if name == "player" {
                    return Ty::Player;
                }
                let found = self.syms.get(name).map(|d| d.sym.clone());
                match found {
                    Some(sym) => {
                        if let Some(t) = sym.as_type(name) {
                            self.used.insert(name.clone());
                            t
                        } else {
                            let kind = sym.kind();
                            self.push(
                                Diagnostic::new(
                                    Code::E2005,
                                    span.get(),
                                    format!("`{name}` is a {kind}, not a type"),
                                )
                                .label("not a type")
                                .help(TYPE_HELP),
                            );
                            Ty::Error
                        }
                    }
                    None => {
                        let d = Diagnostic::new(
                            Code::E2005,
                            span.get(),
                            format!("unknown type `{name}`"),
                        )
                        .label("no type with this name");
                        let d = self.did_you_mean(d, name, &self.type_names(), TYPE_HELP);
                        self.push(d);
                        Ty::Error
                    }
                }
            }
        }
    }

    /// The type of a `per` key (`E2027`, `E2005`).
    pub(super) fn per_type(&mut self, per: &str, span: Span) -> Ty {
        if per == "player" {
            return Ty::Player;
        }
        let found = self.syms.get(per).map(|d| d.sym.clone());
        match found {
            Some(sym) => match sym.as_type(per) {
                Some(t) => {
                    self.used.insert(per.to_owned());
                    t
                }
                None => {
                    self.push(
                        Diagnostic::new(Code::E2027, span, format!("invalid `per` key `{per}`"))
                            .label(format!("`{per}` is a {}, not a type", sym.kind()))
                            .help("use `player`, an enum, a node, edge or cell type"),
                    );
                    Ty::Error
                }
            },
            None => {
                let d = Diagnostic::new(Code::E2005, span, format!("unknown type `{per}`"))
                    .label("no type with this name");
                let d = self.did_you_mean(d, per, &self.type_names(), PER_HELP);
                self.push(d);
                Ty::Error
            }
        }
    }

    /// Names of the finite types, for suggestions.
    pub(super) fn type_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .syms
            .iter()
            .filter(|(n, d)| d.sym.as_type(n).is_some())
            .map(|(n, _)| n.clone())
            .collect();
        names.push("player".into());
        names
    }

    /// Names of the declarations for which `filter` holds.
    pub(super) fn names_where(&self, filter: impl Fn(&Sym) -> bool) -> Vec<String> {
        self.syms
            .iter()
            .filter(|(_, d)| filter(&d.sym))
            .map(|(n, _)| n.clone())
            .collect()
    }

    /// Adds "did you mean `x`? (declared at line N)" as help when a
    /// candidate is close, `otherwise` when none is.
    pub(super) fn did_you_mean(
        &self,
        d: Diagnostic,
        typed: &str,
        candidates: &[String],
        otherwise: &str,
    ) -> Diagnostic {
        let refs: Vec<&str> = candidates.iter().map(String::as_str).collect();
        match suggest::closest(typed, &refs) {
            Some(best) => match self.decl_line(best) {
                Some(line) => d.help(format!("did you mean `{best}`? (declared at line {line})")),
                None => d.help(format!("did you mean `{best}`?")),
            },
            None => d.help(otherwise),
        }
    }
}

/// The span of a type expression.
pub(crate) fn type_span(ty: &Type) -> Span {
    match ty {
        Type::IntType { span, .. } | Type::BoolType { span } | Type::NamedType { span, .. } => {
            span.get()
        }
    }
}

pub(crate) const TYPE_HELP: &str =
    "use `int A to B`, `bool`, `player` or a declared enum, node, edge or cell type";
const PER_HELP: &str = "use `player`, an enum, a node, edge or cell type";
