//! Names, types and zones in expressions and statements (sections 6, 8, 9
//! and 14.2 of the spec).

use std::collections::BTreeSet;

use crate::ast::{Amount, BinaryOp, Board, Component, Expr, Stmt, UnaryOp, ZoneRef};
use crate::diagnostic::{Code, Diagnostic};
use crate::span::Span;

use super::Validator;
use super::symbols::{PREDECLARED, Sym, Ty, ZoneInfo};

/// Where an expression stands: decides whether `actor` exists and whether
/// the expression must be constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ctx {
    Setup,
    Action,
    Trigger,
    Condition,
    Invariant,
    Final,
    /// A constant position (section 6.5).
    Const,
}

/// The block a statement is in, for `E2021`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    Setup,
    Cost,
    Effect,
    Final,
}

/// A local name.
#[derive(Clone, Debug)]
pub(crate) struct Local {
    pub(crate) name: String,
    pub(crate) ty: Ty,
    /// The `per` key of a condition or trigger (section 6.2): a value that
    /// hides the type of the same name.
    pub(crate) per_key: bool,
}

/// The locals visible at a point and the context.
#[derive(Clone, Debug)]
pub(crate) struct Scope {
    pub(crate) ctx: Ctx,
    pub(crate) locals: Vec<Local>,
}

impl Scope {
    pub(crate) fn new(ctx: Ctx) -> Scope {
        Scope {
            ctx,
            locals: Vec::new(),
        }
    }

    fn local(&self, name: &str) -> Option<&Local> {
        self.locals.iter().rev().find(|l| l.name == name)
    }
}

/// What a condition is for, for the label of `E2008`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CondKind {
    When,
    Require,
    If,
    Invariant,
}

/// The result of reading an expression as a zone instance.
enum ZoneLookup {
    Zone(String, ZoneInfo),
    /// The name is unknown; `E2003` is reported.
    Unknown,
    /// The name is something else (a set, a value).
    NotZone,
}

const COND_HELP_GENERIC: &str = "compare the number with `==`, `!=`, `<`, `<=`, `>` or `>=`";

impl Validator<'_> {
    // ----- component kinds and sources (section 14.2) -----

    /// Computes which kinds can be in each zone and which zones have a
    /// source, from `start` and every `move` and `deal` in the file.
    pub(super) fn collect_kinds(&mut self) {
        let p = self.p;
        for component in &p.components {
            let (name, start) = match component {
                Component::Token(t) => (&t.name, &t.start),
                Component::Card(c) => (&c.name, &c.start),
                _ => continue,
            };
            self.kinds
                .entry(start.zone.clone())
                .or_default()
                .insert(name.clone());
            self.sources.insert(start.zone.clone());
        }
        let mut flows: Vec<(String, String)> = Vec::new();
        let mut blocks: Vec<&Vec<Stmt>> = vec![&p.setup];
        for action in &p.actions {
            blocks.extend(action.cost.iter());
            blocks.extend(action.effect.iter());
        }
        for trigger in &p.triggers {
            blocks.push(&trigger.effect);
        }
        if let Some(final_block) = p.scoring.as_ref().and_then(|s| s.final_block.as_ref()) {
            blocks.push(final_block);
        }
        for block in blocks {
            collect_flows(block, &mut flows);
        }
        for (_, to) in &flows {
            self.sources.insert(to.clone());
        }
        // The smallest sets: repeat until nothing changes. Each round adds
        // at least one kind, so this ends.
        loop {
            let mut changed = false;
            for (from, to) in &flows {
                let add: Vec<String> = self
                    .kinds
                    .get(from)
                    .map(|k| k.iter().cloned().collect())
                    .unwrap_or_default();
                let target = self.kinds.entry(to.clone()).or_default();
                for kind in add {
                    changed |= target.insert(kind);
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// `true` when the zone can hold components that look different: more
    /// than one kind, or a card kind (section 9.1).
    fn distinguishable(&self, zone: &str) -> bool {
        let Some(kinds) = self.kinds.get(zone) else {
            return false;
        };
        kinds.len() > 1
            || kinds
                .iter()
                .any(|k| matches!(self.syms.get(k).map(|d| &d.sym), Some(Sym::Card)))
    }

    // ----- locals -----

    /// Introduces a local (`E2007` when it hides another name).
    pub(super) fn bind_local(&mut self, sc: &mut Scope, name: &str, ty: Ty, span: Span) {
        let hidden = if let Some(local) = sc.local(name) {
            Some(if local.per_key {
                format!("the key `{name}`")
            } else {
                format!("local `{name}`")
            })
        } else if let Some(decl) = self.syms.get(name) {
            Some(format!("{} `{name}`", decl.sym.kind()))
        } else if PREDECLARED.contains(&name) {
            Some(format!("the predeclared name `{name}`"))
        } else {
            None
        };
        if let Some(hidden) = hidden {
            self.push(
                Diagnostic::new(Code::E2007, span, format!("local `{name}` hides {hidden}"))
                    .label("already a name here")
                    .help(format!(
                        "pick another name for the local, for example `{name}_n`"
                    )),
            );
        }
        sc.locals.push(Local {
            name: name.to_owned(),
            ty,
            per_key: false,
        });
    }

    // ----- expressions -----

    /// Checks a condition: a `bool` expression (`E2008` otherwise).
    pub(super) fn cond(&mut self, e: &Expr, sc: &Scope, kind: CondKind) {
        let ty = self.expr(e, sc);
        if ty.fits(&Ty::Bool) {
            return;
        }
        let found = ty.show();
        let label = match (kind, &ty) {
            (CondKind::Invariant, _) => format!("an invariant must be `bool`, this is `{found}`"),
            (_, Ty::Int) => format!("`{}` needs a condition, this is a number", kind_word(kind)),
            _ => format!("`{}` needs a condition, this is `{found}`", kind_word(kind)),
        };
        let help = if ty == Ty::Int {
            match self.text_of(e.span()) {
                Some(text) if text.chars().count() <= 30 => {
                    format!("compare the number, for example `{text} > 0`")
                }
                _ => COND_HELP_GENERIC.to_owned(),
            }
        } else {
            "use a condition here, for example a comparison with `==`".to_owned()
        };
        self.push(
            Diagnostic::new(
                Code::E2008,
                e.span(),
                format!("expected `bool`, found `{found}`"),
            )
            .label(label)
            .help(help),
        );
    }

    /// Checks `e` and reports `E2008` unless it has type `want`.
    pub(super) fn expect(&mut self, e: &Expr, sc: &Scope, want: &Ty) -> Ty {
        let ty = self.expr(e, sc);
        self.mismatch(e.span(), want, &ty);
        ty
    }

    fn mismatch(&mut self, span: Span, want: &Ty, found: &Ty) {
        if want.fits(found) {
            return;
        }
        let (w, f) = (want.show(), found.show());
        self.push(
            Diagnostic::new(Code::E2008, span, format!("expected `{w}`, found `{f}`"))
                .label(format!("this is `{f}`"))
                .help(format!("`{w}` expected here, found `{f}`")),
        );
    }

    fn wrong_kind(&mut self, span: Span, message: String, help: &str) -> Ty {
        self.push(
            Diagnostic::new(Code::E2008, span, message)
                .label("not a value")
                .help(help.to_owned()),
        );
        Ty::Error
    }

    /// The type of a value expression.
    pub(super) fn expr(&mut self, e: &Expr, sc: &Scope) -> Ty {
        match e {
            Expr::Int { .. } => Ty::Int,
            Expr::Bool { .. } => Ty::Bool,
            Expr::Paren { expr, .. } => self.expr(expr, sc),
            Expr::Name { name, span } => self.name(name, span.get(), sc),
            Expr::Call { callee, args, span } => self.call(callee, args, span.get(), sc),
            Expr::Comprehension {
                callee,
                body,
                var,
                over,
                span,
            } => self.comprehension(callee, body, var, over, span.get(), sc),
            Expr::Attr { object, attr, span } => self.attr(object, attr, span.get(), sc),
            Expr::Unary { op, operand, .. } => match op {
                UnaryOp::Neg => {
                    self.expect(operand, sc, &Ty::Int);
                    Ty::Int
                }
                UnaryOp::Not => {
                    self.expect(operand, sc, &Ty::Bool);
                    Ty::Bool
                }
            },
            Expr::Binary {
                op, left, right, ..
            } => self.binary(*op, left, right, sc),
            Expr::InRange {
                value, min, max, ..
            } => {
                self.expect(value, sc, &Ty::Int);
                self.expect(min, sc, &Ty::Int);
                self.expect(max, sc, &Ty::Int);
                Ty::Bool
            }
            Expr::Range { span, .. } => self.wrong_kind(
                span.get(),
                "a range is a set, not a value".into(),
                "use a range only after `in` in `for` or in a comprehension",
            ),
        }
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, sc: &Scope) -> Ty {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                self.expect(left, sc, &Ty::Bool);
                self.expect(right, sc, &Ty::Bool);
                Ty::Bool
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                let l = self.expr(left, sc);
                let r = self.expr(right, sc);
                if matches!(l, Ty::Component(_)) || matches!(r, Ty::Component(_)) {
                    let span = left.span().to(right.span());
                    self.push(
                        Diagnostic::new(Code::E2008, span, "components cannot be compared")
                            .label("two components")
                            .help("compare their fields, for example `top(a).rank == top(b).rank`"),
                    );
                } else {
                    self.mismatch(right.span(), &l, &r);
                }
                Ty::Bool
            }
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                self.expect(left, sc, &Ty::Int);
                self.expect(right, sc, &Ty::Int);
                Ty::Bool
            }
            _ => {
                self.expect(left, sc, &Ty::Int);
                self.expect(right, sc, &Ty::Int);
                Ty::Int
            }
        }
    }

    /// `actor` (section 8.4, `E2012`).
    fn actor(&mut self, span: Span, sc: &Scope) -> Ty {
        let place = match sc.ctx {
            Ctx::Action | Ctx::Trigger | Ctx::Condition => return Ty::Player,
            Ctx::Setup => "in setup",
            Ctx::Invariant => "in an invariant",
            Ctx::Final => "in `final`",
            Ctx::Const => return self.not_constant(span, "`actor` changes during a game"),
        };
        self.push(
            Diagnostic::new(
                Code::E2012,
                span,
                format!("`actor` is not available {place}"),
            )
            .label("no player acts here")
            .help("loop over `players`, or move the rule into an action, a trigger or an end condition"),
        );
        Ty::Error
    }

    pub(super) fn not_constant(&mut self, span: Span, label: &str) -> Ty {
        self.push(
            Diagnostic::new(Code::E2013, span, "not a constant expression")
                .label(label.to_owned())
                .help("use only literals, params, `count(players)` and arithmetic here"),
        );
        Ty::Error
    }

    fn name(&mut self, name: &str, span: Span, sc: &Scope) -> Ty {
        if let Some(local) = sc.local(name) {
            return local.ty.clone();
        }
        match name {
            "actor" => return self.actor(span, sc),
            "turns" => {
                if sc.ctx == Ctx::Const {
                    return self.not_constant(span, "`turns` changes during a game");
                }
                return Ty::Int;
            }
            "players" => {
                return self.wrong_kind(
                    span,
                    "`players` is a set, not a value".into(),
                    "use `players` after `in`, or count them with `count(players)`",
                );
            }
            _ => {}
        }
        let sym = self.syms.get(name).map(|d| d.sym.clone());
        if sym.is_some() {
            self.used.insert(name.to_owned());
        }
        match sym {
            Some(Sym::Param(ty)) => ty,
            Some(Sym::EnumValue(e)) => Ty::Enum(e),
            Some(Sym::NodeValue(t)) => Ty::Node(t),
            Some(Sym::EdgeValue(t)) => Ty::Edge(t),
            Some(Sym::Counter(per)) => {
                if sc.ctx == Ctx::Const {
                    return self.not_constant(span, "a counter changes during a game");
                }
                if let Some(per) = per {
                    self.push(
                        Diagnostic::new(Code::E2009, span, format!("counter `{name}` needs a key"))
                            .label(format!("`{name}` is `per {per}`"))
                            .help(format!("write `{name}(<key>)`, the key a `{per}`")),
                    );
                }
                Ty::Int
            }
            // Section 6.5: a zone is state, never a constant.
            Some(Sym::Zone(_)) if sc.ctx == Ctx::Const => {
                self.not_constant(span, "a zone changes during a game")
            }
            Some(Sym::Zone(_)) => self.wrong_kind(
                span,
                format!("zone `{name}` is not a value"),
                &format!("count its components with `count({name})`"),
            ),
            Some(sym) => {
                let kind = sym.kind();
                self.wrong_kind(
                    span,
                    format!("{kind} `{name}` is not a value"),
                    "use a param, a counter, a local or an enum, node or edge value",
                )
            }
            None if PREDECLARED.contains(&name) => {
                self.push(
                    Diagnostic::new(Code::E2009, span, format!("`{name}` needs arguments"))
                        .label("a function of the language")
                        .help(format!("call it, for example `{name}(...)`")),
                );
                Ty::Error
            }
            None => {
                let d = Diagnostic::new(Code::E2002, span, format!("unknown name `{name}`"))
                    .label("not declared");
                let mut candidates = self.names_where(|s| {
                    matches!(
                        s,
                        Sym::Param(_)
                            | Sym::Counter(_)
                            | Sym::EnumValue(_)
                            | Sym::NodeValue(_)
                            | Sym::EdgeValue(_)
                    )
                });
                candidates.extend(sc.locals.iter().map(|l| l.name.clone()));
                candidates.extend(["actor".to_owned(), "turns".to_owned()]);
                let otherwise =
                    format!("declare `{name}` as a param or a counter, or fix the name");
                let d = self.did_you_mean(d, name, &candidates, &otherwise);
                self.push(d);
                Ty::Error
            }
        }
    }

    fn arity(
        &mut self,
        callee: &str,
        args: &[Expr],
        want: usize,
        span: Span,
        params: &str,
        sc: &Scope,
    ) -> bool {
        if args.len() == want {
            return true;
        }
        // The arguments are still read, so unknown names in them are
        // reported too.
        self.loose_args(args, sc);
        let noun = if want == 1 { "argument" } else { "arguments" };
        self.push(
            Diagnostic::new(
                Code::E2009,
                span,
                format!("`{callee}` takes {want} {noun}, found {}", args.len()),
            )
            .label(format!("`{callee}({params})`"))
            .help(format!("`{callee}` takes {params}")),
        );
        false
    }

    /// Reads the arguments of a call that is wrong in itself: a zone
    /// instance stays a zone, anything else is an expression.
    fn loose_args(&mut self, args: &[Expr], sc: &Scope) {
        for a in args {
            let zone_name = match a {
                Expr::Name { name, .. } | Expr::Call { callee: name, .. } => {
                    matches!(self.syms.get(name).map(|d| &d.sym), Some(Sym::Zone(_)))
                        && sc.local(name).is_none()
                }
                _ => false,
            };
            if zone_name {
                let _ = self.zone_expr(a, sc);
            } else {
                self.expr(a, sc);
            }
        }
    }

    fn call(&mut self, callee: &str, args: &[Expr], span: Span, sc: &Scope) -> Ty {
        if sc.ctx == Ctx::Const {
            let constant = match callee {
                "min" | "max" => true,
                "count" => {
                    matches!(args, [Expr::Name { name, .. }] if name == "players")
                }
                _ => false,
            };
            if !constant {
                return self.not_constant(span, "only `min`, `max` and `count(players)` here");
            }
        }
        if sc.local(callee).is_some() {
            self.loose_args(args, sc);
            return self.wrong_kind(
                Validator::head(span, callee),
                format!("local `{callee}` is not a function"),
                "call a function, a counter with `per`, or a cell type",
            );
        }
        // Predeclared values (section 3.7) are known names, not functions.
        if matches!(callee, "turns" | "actor" | "player" | "players") {
            self.loose_args(args, sc);
            return self.wrong_kind(
                Validator::head(span, callee),
                format!("`{callee}` is not a function"),
                "call a function, a counter with `per`, or a cell type",
            );
        }
        if matches!(
            callee,
            "all" | "any" | "sum" | "neighbors" | "parallel" | "connected" | "longest_trail"
        ) {
            self.loose_args(args, sc);
        }
        match callee {
            "count" => {
                if self.arity(callee, args, 1, span, "a zone or a set", sc)
                    && let Some(arg) = args.first()
                    && let ZoneLookup::NotZone = self.zone_expr(arg, sc)
                {
                    self.set(arg, sc);
                }
                return Ty::Int;
            }
            "top" => {
                if !self.arity(callee, args, 1, span, "an ordered zone", sc) {
                    return Ty::Component(None);
                }
                return match args.first().map(|a| self.zone_expr(a, sc)) {
                    Some(ZoneLookup::Zone(zone, info)) => {
                        if !info.ordered {
                            self.unordered(span, "top", &zone, &info);
                        }
                        Ty::Component(Some(zone))
                    }
                    Some(ZoneLookup::NotZone) => self.wrong_kind(
                        args.first().map_or(span, Expr::span),
                        "`top` needs a zone".into(),
                        "write `top(<zone>)` with an ordered zone",
                    ),
                    _ => Ty::Component(None),
                };
            }
            "at" => {
                if !self.arity(callee, args, 2, span, "a zone and a position", sc) {
                    return Ty::Component(None);
                }
                let zone = args.first().map(|a| self.zone_expr(a, sc));
                if let Some(i) = args.get(1) {
                    self.expect(i, sc, &Ty::Int);
                }
                return match zone {
                    Some(ZoneLookup::Zone(zone, _)) => Ty::Component(Some(zone)),
                    Some(ZoneLookup::NotZone) => self.wrong_kind(
                        args.first().map_or(span, Expr::span),
                        "`at` needs a zone".into(),
                        "write `at(<zone>, <position>)`",
                    ),
                    _ => Ty::Component(None),
                };
            }
            "next" | "seat" => {
                if self.arity(callee, args, 1, span, "a player", sc)
                    && let Some(a) = args.first()
                {
                    self.expect(a, sc, &Ty::Player);
                }
                return if callee == "next" {
                    Ty::Player
                } else {
                    Ty::Int
                };
            }
            "min" | "max" => {
                if self.arity(callee, args, 2, span, "two numbers", sc) {
                    for a in args {
                        self.expect(a, sc, &Ty::Int);
                    }
                }
                return Ty::Int;
            }
            "adjacent" => {
                if self.arity(callee, args, 2, span, "two nodes or two cells", sc) {
                    let types: Vec<Ty> = args.iter().map(|a| self.expr(a, sc)).collect();
                    if let (Some(a), Some(b)) = (types.first(), types.get(1)) {
                        if !matches!(a, Ty::Node(_) | Ty::Cell(_) | Ty::Error) {
                            self.mismatch(
                                args.first().map_or(span, Expr::span),
                                &Ty::Node("node".into()),
                                a,
                            );
                        } else {
                            self.mismatch(args.get(1).map_or(span, Expr::span), a, b);
                        }
                    }
                }
                return Ty::Bool;
            }
            "all" | "any" | "sum" => {
                self.push(
                    Diagnostic::new(
                        Code::E2009,
                        span,
                        format!("`{callee}` takes a comprehension"),
                    )
                    .label("no `for` inside")
                    .help(format!("write `{callee}(<value> for x in <set>)`")),
                );
                return if callee == "sum" { Ty::Int } else { Ty::Bool };
            }
            "neighbors" | "parallel" => {
                return self.wrong_kind(
                    span,
                    format!("`{callee}(...)` is a set, not a value"),
                    "use it after `in` in `for` or in a comprehension, or in `count(...)`",
                );
            }
            "connected" | "longest_trail" => {
                self.push(
                    Diagnostic::new(
                        Code::E2009,
                        span,
                        format!("`{callee}` takes a comprehension over edges"),
                    )
                    .label("no `for` inside")
                    .help("write the edges as `e for e in <edge type> if <condition>`"),
                );
                return Ty::Error;
            }
            _ => {}
        }
        let sym = self.syms.get(callee).map(|d| d.sym.clone());
        if sym.is_some() {
            self.used.insert(callee.to_owned());
        }
        match sym {
            Some(Sym::Counter(per)) => {
                match per {
                    Some(per) => {
                        if self.arity(callee, args, 1, span, &format!("a key of type `{per}`"), sc)
                        {
                            let key = self.per_key_type(&per);
                            if let Some(a) = args.first() {
                                self.expect(a, sc, &key);
                            }
                        }
                    }
                    None => {
                        self.push(
                            Diagnostic::new(
                                Code::E2009,
                                span,
                                format!("counter `{callee}` takes no key"),
                            )
                            .label(format!("`{callee}` has no `per`"))
                            .help(format!("write `{callee}` without parentheses")),
                        );
                    }
                }
                Ty::Int
            }
            Some(Sym::CellType(_)) => {
                if self.arity(callee, args, 2, span, "two numbers", sc) {
                    for a in args {
                        self.expect(a, sc, &Ty::Int);
                    }
                }
                Ty::Cell(callee.to_owned())
            }
            Some(Sym::Zone(_)) => {
                for a in args {
                    self.expr(a, sc);
                }
                self.wrong_kind(
                    span,
                    format!("zone `{callee}` is not a value"),
                    &format!("count its components with `count({callee}(...))`"),
                )
            }
            Some(sym) => {
                let kind = sym.kind();
                for a in args {
                    self.expr(a, sc);
                }
                self.wrong_kind(
                    Validator::head(span, callee),
                    format!("{kind} `{callee}` is not a function"),
                    "call a function, a counter with `per`, or a cell type",
                )
            }
            None => {
                for a in args {
                    self.expr(a, sc);
                }
                let d = Diagnostic::new(
                    Code::E2002,
                    Validator::head(span, callee),
                    format!("unknown name `{callee}`"),
                )
                .label("not declared");
                let mut candidates = self.names_where(|s| {
                    matches!(s, Sym::Counter(Some(_)) | Sym::Zone(_) | Sym::CellType(_))
                });
                candidates.extend(PREDECLARED.iter().map(|s| (*s).to_owned()));
                let otherwise = format!("declare `{callee}`, or fix the name");
                let d = self.did_you_mean(d, callee, &candidates, &otherwise);
                self.push(d);
                Ty::Error
            }
        }
    }

    /// The type of the key of a `per` zone, counter, condition or trigger,
    /// without reporting (the declaration reports a bad key).
    pub(super) fn per_key_type(&self, per: &str) -> Ty {
        if per == "player" {
            return Ty::Player;
        }
        self.syms
            .get(per)
            .and_then(|d| d.sym.as_type(per))
            .unwrap_or(Ty::Error)
    }

    fn comprehension(
        &mut self,
        callee: &str,
        body: &Expr,
        var: &str,
        over: &Expr,
        span: Span,
        sc: &Scope,
    ) -> Ty {
        if sc.ctx == Ctx::Const {
            return self.not_constant(span, "a comprehension is not a constant");
        }
        let elem = self.set(over, sc);
        let mut inner = sc.clone();
        let var_span = self.loc.after_keyword(span, "for").unwrap_or(span);
        self.bind_local(&mut inner, var, elem, var_span);
        match callee {
            "all" | "any" => {
                self.cond_plain(body, &inner);
                Ty::Bool
            }
            "sum" => {
                self.expect(body, &inner, &Ty::Int);
                Ty::Int
            }
            "count" => {
                self.expr(body, &inner);
                self.push(
                    Diagnostic::new(
                        Code::E2009,
                        span,
                        "`count` of a comprehension needs a filter",
                    )
                    .label("counts every element")
                    .help("for `count(x for x in s)` without `if`: write `count(s)`"),
                );
                Ty::Int
            }
            _ => {
                self.expr(body, &inner);
                // A known name (declared, local or of the language) is not
                // an unknown name: it is not a function of a comprehension.
                let known = self.syms.contains_key(callee)
                    || sc.local(callee).is_some()
                    || PREDECLARED.contains(&callee)
                    || matches!(callee, "players");
                if known {
                    self.used.insert(callee.to_owned());
                    return self.wrong_kind(
                        Validator::head(span, callee),
                        format!("`{callee}` is not a function that takes a comprehension"),
                        "use `all`, `any` or `sum`",
                    );
                }
                let d = Diagnostic::new(
                    Code::E2002,
                    Validator::head(span, callee),
                    format!("unknown name `{callee}`"),
                )
                .label("not a function that takes a comprehension");
                let d = self.did_you_mean(
                    d,
                    callee,
                    &["all".into(), "any".into(), "sum".into()],
                    "use `all`, `any` or `sum`",
                );
                self.push(d);
                Ty::Error
            }
        }
    }

    /// A `bool` expression whose mismatch is a plain `E2008`.
    fn cond_plain(&mut self, e: &Expr, sc: &Scope) {
        self.expect(e, sc, &Ty::Bool);
    }

    fn attr(&mut self, object: &Expr, attr: &str, span: Span, sc: &Scope) -> Ty {
        if sc.ctx == Ctx::Const {
            return self.not_constant(span, "a field is not a constant");
        }
        let ty = self.expr(object, sc);
        match ty {
            Ty::Error | Ty::Component(None) => Ty::Error,
            Ty::Component(Some(zone)) => self.component_field(&zone, attr, span),
            Ty::Cell(_) => {
                if attr == "x" || attr == "y" {
                    Ty::Int
                } else {
                    self.push(
                        Diagnostic::new(Code::E2010, span, format!("no field `{attr}` on a cell"))
                            .label("cells have `x` and `y`")
                            .help("use `.x` or `.y`"),
                    );
                    Ty::Error
                }
            }
            Ty::Edge(edge_type) => {
                if attr == "a" || attr == "b" {
                    self.edge_end_type(&edge_type)
                } else {
                    self.push(
                        Diagnostic::new(
                            Code::E2010,
                            span,
                            format!("no field `{attr}` on edge type `{edge_type}`"),
                        )
                        .label("unknown field")
                        .help(format!("`{edge_type}` has the fields `a`, `b`")),
                    );
                    Ty::Error
                }
            }
            other => {
                let found = other.show();
                self.push(
                    Diagnostic::new(
                        Code::E2008,
                        object.span(),
                        format!("expected a component, edge or cell, found `{found}`"),
                    )
                    .label(format!("`{found}` has no fields"))
                    .help("read fields of a component, for example `top(<zone>).<field>`"),
                );
                Ty::Error
            }
        }
    }

    /// `x.f` for a component from `zone` (section 14.2, `E2010`).
    fn component_field(&mut self, zone: &str, attr: &str, span: Span) -> Ty {
        let kinds: Vec<String> = self
            .kinds
            .get(zone)
            .map(|k| k.iter().cloned().collect())
            .unwrap_or_default();
        if kinds.is_empty() {
            if !self.unresolved {
                self.push(
                    Diagnostic::new(
                        Code::E2010,
                        span,
                        format!("no field `{attr}` on the components in `{zone}`"),
                    )
                    .label(format!("no component can be in `{zone}`"))
                    .help(format!(
                        "move components into `{zone}`, or read another zone"
                    )),
                );
            }
            return Ty::Error;
        }
        let mut found: Option<Ty> = None;
        let mut ok = true;
        for kind in &kinds {
            let field = self
                .fields
                .get(kind)
                .and_then(|f| f.iter().find(|(n, _)| n == attr))
                .map(|(_, t)| t.clone());
            match (field, &found) {
                (None, _) => ok = false,
                (Some(t), None) => found = Some(t),
                (Some(t), Some(f)) if &t != f => ok = false,
                _ => {}
            }
        }
        if ok {
            return found.unwrap_or(Ty::Error);
        }
        let common: Vec<String> = self.common_fields(&kinds);
        let help = if common.is_empty() {
            format!("the kinds in `{zone}` share no field")
        } else {
            format!(
                "use a field that every component kind in `{zone}` has: {}",
                common
                    .iter()
                    .map(|f| format!("`{f}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let mut d = Diagnostic::new(
            Code::E2010,
            span,
            format!("no field `{attr}` on the components in `{zone}`"),
        )
        .label("unknown field")
        .help(help);
        if let Some(best) =
            crate::suggest::closest(attr, &common.iter().map(String::as_str).collect::<Vec<_>>())
        {
            d = d.help(format!("did you mean `{best}`?"));
        }
        self.push(d);
        Ty::Error
    }

    fn common_fields(&self, kinds: &[String]) -> Vec<String> {
        let mut iter = kinds.iter();
        let Some(first) = iter.next() else {
            return Vec::new();
        };
        let mut common: Vec<(String, Ty)> = self.fields.get(first).cloned().unwrap_or_default();
        for kind in iter {
            let other = self.fields.get(kind).cloned().unwrap_or_default();
            common.retain(|f| other.contains(f));
        }
        common.into_iter().map(|(n, _)| n).collect()
    }

    /// The type of `e.a` and `e.b` for an edge type: the node type of its
    /// ends, if they are all of one type.
    fn edge_end_type(&self, edge_type: &str) -> Ty {
        let mut types: BTreeSet<String> = BTreeSet::new();
        for board in &self.p.board {
            let Board::Graph(g) = board else { continue };
            for et in g.edges.iter().filter(|et| et.name == edge_type) {
                for edge in &et.edges {
                    for end in [&edge.a, &edge.b] {
                        if let Some(Sym::NodeValue(t)) = self.syms.get(end).map(|d| &d.sym) {
                            types.insert(t.clone());
                        }
                    }
                }
            }
        }
        let mut iter = types.into_iter();
        match (iter.next(), iter.next()) {
            (Some(t), None) => Ty::Node(t),
            _ => Ty::Error,
        }
    }

    // ----- sets and zones -----

    /// The element type of a set (section 8.5); `E2008` for anything else.
    pub(super) fn set(&mut self, e: &Expr, sc: &Scope) -> Ty {
        match e {
            Expr::Paren { expr, .. } => self.set(expr, sc),
            Expr::Range { min, max, .. } => {
                self.expect(min, sc, &Ty::Int);
                self.expect(max, sc, &Ty::Int);
                Ty::Int
            }
            Expr::Name { name, span } => {
                if let Some(local) = sc.local(name) {
                    let what = if local.per_key {
                        format!("`{name}` is the key of this declaration here, not a set")
                    } else {
                        format!("local `{name}` is a value, not a set")
                    };
                    let span = span.get();
                    self.push(
                        Diagnostic::new(Code::E2008, span, what)
                            .label("not a set")
                            .help(
                                "loop over `players`, an enum, node, edge or cell type, or a range",
                            ),
                    );
                    return Ty::Error;
                }
                if name == "players" {
                    return Ty::Player;
                }
                let sym = self.syms.get(name).map(|d| d.sym.clone());
                if let Some(t) = sym.as_ref().and_then(|s| s.as_type(name)) {
                    self.used.insert(name.clone());
                    return t;
                }
                if let Some(Sym::Zone(info)) = &sym {
                    if let Some(per) = &info.per {
                        self.used.insert(name.clone());
                        self.push(
                            Diagnostic::new(
                                Code::E2009,
                                span.get(),
                                format!("zone `{name}` needs a key"),
                            )
                            .label(format!("`{name}` is `per {per}`"))
                            .help(format!("write `{name}(<key>)`, the key a `{per}`")),
                        );
                        return Ty::Component(None);
                    }
                    self.used.insert(name.clone());
                    return Ty::Component(Some(name.clone()));
                }
                if name == "player" {
                    return self.wrong_set(
                        span.get(),
                        "`player` is a type, not a set; all players are `players`",
                    );
                }
                let ty = self.expr(e, sc);
                if ty == Ty::Error {
                    return Ty::Error;
                }
                self.wrong_set(e.span(), &format!("expected a set, found `{}`", ty.show()))
            }
            Expr::Call { callee, args, span } => {
                if callee == "neighbors" {
                    if self.arity(callee, args, 1, span.get(), "a node or a cell", sc) {
                        let ty = args.first().map(|a| self.expr(a, sc)).unwrap_or(Ty::Error);
                        return match ty {
                            Ty::Cell(_) => ty,
                            Ty::Node(t) => self.neighbor_type(&t),
                            Ty::Error => Ty::Error,
                            other => {
                                self.mismatch(
                                    args.first().map_or(span.get(), Expr::span),
                                    &Ty::Node("node".into()),
                                    &other,
                                );
                                Ty::Error
                            }
                        };
                    }
                    return Ty::Error;
                }
                if callee == "parallel" {
                    if self.arity(callee, args, 1, span.get(), "an edge", sc) {
                        let ty = args.first().map(|a| self.expr(a, sc)).unwrap_or(Ty::Error);
                        return match ty {
                            Ty::Edge(_) | Ty::Error => ty,
                            other => {
                                self.mismatch(
                                    args.first().map_or(span.get(), Expr::span),
                                    &Ty::Edge("edge".into()),
                                    &other,
                                );
                                Ty::Error
                            }
                        };
                    }
                    return Ty::Error;
                }
                match self.zone_expr(e, sc) {
                    ZoneLookup::Zone(zone, _) => Ty::Component(Some(zone)),
                    ZoneLookup::Unknown => Ty::Error,
                    ZoneLookup::NotZone => {
                        let ty = self.expr(e, sc);
                        if ty == Ty::Error {
                            return Ty::Error;
                        }
                        self.wrong_set(e.span(), &format!("expected a set, found `{}`", ty.show()))
                    }
                }
            }
            _ => {
                let ty = self.expr(e, sc);
                if ty == Ty::Error {
                    return Ty::Error;
                }
                self.wrong_set(e.span(), &format!("expected a set, found `{}`", ty.show()))
            }
        }
    }

    fn wrong_set(&mut self, span: Span, message: &str) -> Ty {
        self.push(
            Diagnostic::new(Code::E2008, span, message.to_owned())
                .label("not a set")
                .help("loop over `players`, an enum, node, edge or cell type, or a range"),
        );
        Ty::Error
    }

    /// The node type of the neighbours of a node type (section 7.5).
    fn neighbor_type(&mut self, node_type: &str) -> Ty {
        let mut types: BTreeSet<String> = BTreeSet::new();
        for board in &self.p.board {
            let Board::Graph(g) = board else { continue };
            for et in &g.edges {
                for edge in &et.edges {
                    let ty = |n: &str| match self.syms.get(n).map(|d| &d.sym) {
                        Some(Sym::NodeValue(t)) => Some(t.clone()),
                        _ => None,
                    };
                    let (a, b) = (ty(&edge.a), ty(&edge.b));
                    if a.as_deref() == Some(node_type) {
                        types.extend(b.clone());
                    }
                    if b.as_deref() == Some(node_type) {
                        types.extend(a);
                    }
                }
            }
        }
        let mut iter = types.into_iter();
        match (iter.next(), iter.next()) {
            (Some(t), None) => Ty::Node(t),
            (None, _) => Ty::Node(node_type.to_owned()),
            _ => Ty::Error,
        }
    }

    /// Reads `z` or `z(k)` as a zone instance where a zone or a set is
    /// expected (`count`, `top`, `at`, a set).
    fn zone_expr(&mut self, e: &Expr, sc: &Scope) -> ZoneLookup {
        let (name, key, span) = match e {
            Expr::Paren { expr, .. } => return self.zone_expr(expr, sc),
            Expr::Name { name, span } => (name, None, span.get()),
            Expr::Call { callee, args, span } if args.len() <= 1 => {
                (callee, args.first(), span.get())
            }
            _ => return ZoneLookup::NotZone,
        };
        if sc.local(name).is_some() {
            return ZoneLookup::NotZone;
        }
        let sym = self.syms.get(name).map(|d| d.sym.clone());
        match sym {
            Some(Sym::Zone(info)) => {
                self.used.insert(name.clone());
                self.zone_key(name, &info, key, span, sc);
                ZoneLookup::Zone(name.clone(), info)
            }
            Some(_) => ZoneLookup::NotZone,
            None if name == "players" || PREDECLARED.contains(&name.as_str()) => {
                ZoneLookup::NotZone
            }
            None => {
                if let Some(k) = key {
                    self.expr(k, sc);
                }
                self.unknown_zone(name, Validator::head(span, name));
                ZoneLookup::Unknown
            }
        }
    }

    /// `E2003` with a suggestion or the list of zones.
    pub(super) fn unknown_zone(&mut self, name: &str, span: Span) {
        let zones: Vec<String> = self
            .p
            .zones
            .iter()
            .map(|z| z.name.clone())
            .filter(|z| self.syms.contains_key(z))
            .collect();
        let otherwise = if !zones.is_empty() && zones.len() <= 8 {
            format!(
                "declare `zone {name}` in `zones`, or use one of: {}",
                zones
                    .iter()
                    .map(|z| format!("`{z}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            format!("declare `zone {name}` in `zones`")
        };
        let mut d = Diagnostic::new(Code::E2003, span, format!("unknown zone `{name}`"))
            .label("no zone with this name");
        if let Some(sym) = self.syms.get(name) {
            d = Diagnostic::new(Code::E2003, span, format!("unknown zone `{name}`"))
                .label(format!("`{name}` is a {}, not a zone", sym.sym.kind()));
        }
        let d = self.did_you_mean(d, name, &zones, &otherwise);
        self.push(d);
    }

    /// The key of a zone instance (`E2009`, `E2008`).
    fn zone_key(
        &mut self,
        zone: &str,
        info: &ZoneInfo,
        key: Option<&Expr>,
        span: Span,
        sc: &Scope,
    ) {
        match (&info.per, key) {
            (Some(per), None) => {
                self.push(
                    Diagnostic::new(Code::E2009, span, format!("zone `{zone}` needs a key"))
                        .label(format!("`{zone}` is `per {per}`"))
                        .help(format!("write `{zone}(<key>)`, the key a `{per}`")),
                );
            }
            (None, Some(k)) => {
                self.expr(k, sc);
                self.push(
                    Diagnostic::new(Code::E2009, span, format!("zone `{zone}` takes no key"))
                        .label(format!("`{zone}` has no `per`"))
                        .help(format!("write `{zone}` without a key")),
                );
            }
            (Some(per), Some(k)) => {
                let want = self.per_key_type(per);
                self.expect(k, sc, &want);
            }
            (None, None) => {}
        }
    }

    /// A zone reference of a statement or of `start`; the zone if it is
    /// known.
    pub(super) fn zone_ref(&mut self, zr: &ZoneRef, sc: &Scope) -> Option<ZoneInfo> {
        let span = Validator::head(zr.span.get(), &zr.zone);
        let sym = self.syms.get(&zr.zone).map(|d| d.sym.clone());
        match sym {
            Some(Sym::Zone(info)) => {
                self.used.insert(zr.zone.clone());
                self.zone_key(&zr.zone, &info, zr.key.as_ref(), zr.span.get(), sc);
                Some(info)
            }
            _ => {
                if let Some(k) = &zr.key {
                    self.expr(k, sc);
                }
                self.unknown_zone(&zr.zone, span);
                None
            }
        }
    }

    /// `E2016`: `top`, `shuffle` or `bottom of` on an unordered zone.
    fn unordered(&mut self, span: Span, what: &str, zone: &str, info: &ZoneInfo) {
        let label = match what {
            "top" => format!("`{zone}` has no top"),
            "shuffle" => format!("`{zone}` has no order to shuffle"),
            _ => format!("`{zone}` has no bottom"),
        };
        let help = match self.loc.property(info.span, "ordered") {
            Some(at) => format!(
                "change `ordered: false` to `ordered: true` in zone `{zone}` (line {})",
                at.line
            ),
            None if info.span.is_unknown() => format!("add `ordered: true` to zone `{zone}`"),
            None => format!(
                "add `ordered: true` to zone `{zone}` (line {})",
                info.span.line
            ),
        };
        self.push(
            Diagnostic::new(
                Code::E2016,
                span,
                format!("`{what}` needs an ordered zone, `{zone}` is not ordered"),
            )
            .label(label)
            .note("only an ordered zone has a top and a bottom")
            .help(help),
        );
    }

    // ----- statements -----

    /// Checks the statements of a block; locals end with it.
    pub(super) fn stmts(&mut self, body: &[Stmt], sc: &mut Scope, block: Block) {
        let mark = sc.locals.len();
        for s in body {
            self.stmt(s, sc, block);
        }
        sc.locals.truncate(mark);
    }

    fn not_allowed(&mut self, span: Span, keyword: &str, block: Block) {
        let (name, help) = match block {
            Block::Cost => ("cost", "`cost` takes only `move` and counter assignments"),
            _ => (
                "final",
                "`final` takes no `move`, `deal`, `shuffle` or `roll`",
            ),
        };
        self.push(
            Diagnostic::new(
                Code::E2021,
                Validator::head(span, keyword),
                format!("`{keyword}` is not allowed in `{name}`"),
            )
            .label(format!("not allowed in `{name}`"))
            .help(help),
        );
    }

    fn stmt(&mut self, s: &Stmt, sc: &mut Scope, block: Block) {
        match s {
            Stmt::Move(m) => {
                if block == Block::Final {
                    self.not_allowed(m.span.get(), "move", block);
                }
                if let Amount::Expr(n) = &m.amount {
                    self.expect(n, sc, &Ty::Int);
                }
                let from = self.zone_ref(&m.from, sc);
                let to = self.zone_ref(&m.to, sc);
                if m.bottom
                    && let Some(info) = &to
                    && !info.ordered
                {
                    self.unordered(m.to.span.get(), "bottom of", &m.to.zone, info);
                }
                if let (Amount::Expr(_), Some(info)) = (&m.amount, &from)
                    && !info.ordered
                    && self.distinguishable(&m.from.zone)
                {
                    self.ambiguous(m.from.span.get(), "move", &m.from.zone);
                }
            }
            Stmt::Deal(d) => {
                if matches!(block, Block::Cost | Block::Final) {
                    self.not_allowed(d.span.get(), "deal", block);
                }
                if let Amount::Expr(n) = &d.amount {
                    self.expect(n, sc, &Ty::Int);
                }
                let from = self.zone_ref(&d.from, sc);
                let span = self
                    .loc
                    .last_after_keyword(d.span.get(), "to")
                    .unwrap_or(d.span.get());
                let target = self.syms.get(&d.to).map(|x| x.sym.clone());
                match target {
                    Some(Sym::Zone(info)) => {
                        self.used.insert(d.to.clone());
                        if info.per.as_deref() != Some("player") {
                            self.push(
                                Diagnostic::new(
                                    Code::E2022,
                                    span,
                                    format!("deal target `{}` is not a `per player` zone", d.to),
                                )
                                .label("not one zone per player")
                                .help("deal to a `per player` zone, or use `move`"),
                            );
                        }
                    }
                    _ => self.unknown_zone(&d.to, span),
                }
                if d.from.zone == d.to {
                    self.push(
                        Diagnostic::new(
                            Code::E2039,
                            d.from.span.get(),
                            format!("deal source is an instance of its target `{}`", d.to),
                        )
                        .label("the cards would go round in a circle")
                        .help("deal from a zone without `per player`, such as a deck"),
                    );
                }
                if let Some(info) = &from
                    && !info.ordered
                    && self.distinguishable(&d.from.zone)
                {
                    self.ambiguous(d.from.span.get(), "deal", &d.from.zone);
                }
            }
            Stmt::Shuffle(sh) => {
                if matches!(block, Block::Cost | Block::Final) {
                    self.not_allowed(sh.span.get(), "shuffle", block);
                }
                if let Some(info) = self.zone_ref(&sh.zone, sc)
                    && !info.ordered
                {
                    self.unordered(sh.span.get(), "shuffle", &sh.zone.zone, &info);
                }
            }
            Stmt::Let(l) => {
                if block == Block::Cost {
                    self.not_allowed(l.span.get(), "let", block);
                }
                let ty = self.expr(&l.value, sc);
                let span = self
                    .loc
                    .after_keyword(l.span.get(), "let")
                    .unwrap_or(l.span.get());
                self.bind_local(sc, &l.name, ty, span);
            }
            Stmt::LetRoll(l) => {
                if matches!(block, Block::Cost | Block::Final) {
                    let span = self
                        .loc
                        .word(l.span.get(), "roll", 0)
                        .unwrap_or(l.span.get());
                    self.not_allowed(span, "roll", block);
                }
                self.expect(&l.min, sc, &Ty::Int);
                self.expect(&l.max, sc, &Ty::Int);
                let span = self
                    .loc
                    .after_keyword(l.span.get(), "let")
                    .unwrap_or(l.span.get());
                self.bind_local(sc, &l.name, Ty::Int, span);
            }
            Stmt::Assign(a) => {
                self.assign_target(
                    &a.target.name,
                    a.target.key.as_ref(),
                    a.target.span.get(),
                    sc,
                );
                self.expect(&a.value, sc, &Ty::Int);
            }
            Stmt::If(i) => {
                if block == Block::Cost {
                    self.not_allowed(i.span.get(), "if", block);
                }
                for branch in &i.branches {
                    self.cond(&branch.cond, sc, CondKind::If);
                    self.stmts(&branch.body, sc, block);
                }
                if let Some(e) = &i.else_branch {
                    self.stmts(&e.body, sc, block);
                }
            }
            Stmt::For(f) => {
                if block == Block::Cost {
                    self.not_allowed(f.span.get(), "for", block);
                }
                let elem = self.set(&f.over, sc);
                let mark = sc.locals.len();
                let span = self
                    .loc
                    .after_keyword(f.span.get(), "for")
                    .unwrap_or(f.span.get());
                self.bind_local(sc, &f.var, elem, span);
                self.stmts(&f.body, sc, block);
                sc.locals.truncate(mark);
            }
        }
    }

    fn ambiguous(&mut self, span: Span, what: &str, zone: &str) {
        let help = if what == "move" {
            format!(
                "make `{zone}` `ordered: true`, or use `all`; the engine must not choose components"
            )
        } else {
            format!("make `{zone}` `ordered: true`; the engine must not choose components")
        };
        self.push(
            Diagnostic::new(
                Code::E2015,
                span,
                format!("ambiguous `{what}` from unordered zone `{zone}`"),
            )
            .label("which components would move is not defined")
            .help(help),
        );
    }

    /// The target of an assignment must be a counter (`E2020`).
    fn assign_target(&mut self, name: &str, key: Option<&Expr>, span: Span, sc: &Scope) {
        let name_span = Validator::head(span, name);
        if sc.local(name).is_some() {
            self.push(
                Diagnostic::new(
                    Code::E2020,
                    name_span,
                    format!("cannot assign to `{name}`: it is a local, not a counter"),
                )
                .label("locals cannot change")
                .help("declare a `counter`, or use `let` for a local value"),
            );
            return;
        }
        let sym = self.syms.get(name).map(|d| d.sym.clone());
        match sym {
            Some(Sym::Counter(per)) => {
                self.used.insert(name.to_owned());
                match (per, key) {
                    (Some(per), None) => self.push(
                        Diagnostic::new(Code::E2009, span, format!("counter `{name}` needs a key"))
                            .label(format!("`{name}` is `per {per}`"))
                            .help(format!("write `{name}(<key>)`, the key a `{per}`")),
                    ),
                    (None, Some(k)) => {
                        self.expr(k, sc);
                        self.push(
                            Diagnostic::new(
                                Code::E2009,
                                span,
                                format!("counter `{name}` takes no key"),
                            )
                            .label(format!("`{name}` has no `per`"))
                            .help(format!("write `{name}` without a key")),
                        );
                    }
                    (Some(per), Some(k)) => {
                        let want = self.per_key_type(&per);
                        self.expect(k, sc, &want);
                    }
                    (None, None) => {}
                }
            }
            Some(sym) => {
                self.used.insert(name.to_owned());
                let kind = sym.kind();
                self.push(
                    Diagnostic::new(
                        Code::E2020,
                        name_span,
                        format!("cannot assign to `{name}`: it is a {kind}, not a counter"),
                    )
                    .label("only counters change")
                    .help("declare a `counter`, or use `let` for a local value"),
                );
            }
            None => {
                let d = Diagnostic::new(Code::E2002, name_span, format!("unknown name `{name}`"))
                    .label("not declared");
                let candidates = self.names_where(|s| matches!(s, Sym::Counter(_)));
                let otherwise = format!("declare `counter {name}` in `components`");
                let d = self.did_you_mean(d, name, &candidates, &otherwise);
                self.push(d);
            }
        }
    }
}

fn kind_word(kind: CondKind) -> &'static str {
    match kind {
        CondKind::When => "when",
        CondKind::Require => "require",
        CondKind::If => "if",
        CondKind::Invariant => "invariant",
    }
}

/// Every `move` and `deal` of a block as (from zone, to zone).
fn collect_flows(body: &[Stmt], out: &mut Vec<(String, String)>) {
    for s in body {
        match s {
            Stmt::Move(m) => out.push((m.from.zone.clone(), m.to.zone.clone())),
            Stmt::Deal(d) => out.push((d.from.zone.clone(), d.to.clone())),
            Stmt::If(i) => {
                for b in &i.branches {
                    collect_flows(&b.body, out);
                }
                if let Some(e) = &i.else_branch {
                    collect_flows(&e.body, out);
                }
            }
            Stmt::For(f) => collect_flows(&f.body, out),
            _ => {}
        }
    }
}
