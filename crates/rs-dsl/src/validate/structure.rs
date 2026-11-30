//! Sections, declarations and rules: everything that is not an expression
//! of its own (sections 5, 7 and 14.1 of the spec).

use crate::ast::{Board, Component, Expr, Field, Type};
use crate::diagnostic::{Code, Diagnostic};
use crate::locate::SECTION_WORDS;
use crate::span::Span;

use super::Validator;
use super::exprs::{Block, CondKind, Ctx, Local, Scope};
use super::symbols::{Sym, Ty};

/// Required sections (section 5.1).
const REQUIRED: [&str; 5] = ["game", "players", "turn", "actions", "end"];

impl Validator<'_> {
    /// `E2001`, `E2019`, `E2029`, the turn order.
    pub(super) fn check_structure(&mut self) {
        let p = self.p;
        let present = self.loc.sections();
        // An empty section and an absent one have equal ASTs (section 13.2)
        // and the formatter removes empty sections, so both give the same
        // code: `E2001` for `actions` without an action, `E2019` for `end`
        // without a condition (section 14). Only the place and the wording
        // use the source.
        for name in REQUIRED {
            let missing = match name {
                "game" => p.game.is_none(),
                "players" => p.players.is_none(),
                "turn" => p.turn.is_none(),
                "actions" => p.actions.is_empty(),
                _ => p.end.is_empty(),
            };
            if missing {
                self.missing_section(name, &present);
            }
        }
        if let Some(players) = &p.players
            && !(1 <= players.min && players.min <= players.max && players.max <= 64)
        {
            let span = self
                .loc
                .property_value(players.span.get(), "count")
                .unwrap_or(players.span.get());
            let label = if players.min == 0 {
                "a game needs at least 1 player".to_owned()
            } else if players.min > players.max {
                format!("`{} to {}` is empty", players.min, players.max)
            } else {
                "at most 64 players".to_owned()
            };
            self.push(
                Diagnostic::new(Code::E2029, span, "invalid player count")
                    .label(label)
                    .help("write `count: N` or `count: A to B` with 1 <= A <= B <= 64"),
            );
        }
        if let Some(turn) = &p.turn
            && turn.order != "seats"
        {
            let span = self
                .loc
                .value_after(turn.span.get(), "order")
                .unwrap_or(turn.span.get());
            let d = Diagnostic::new(
                Code::E2002,
                span,
                format!("unknown turn order `{}`", turn.order),
            )
            .label("not a turn order");
            let d = self.did_you_mean(d, &turn.order, &["seats".into()], "write `order: seats`");
            self.push(d);
        }
    }

    fn missing_section(&mut self, name: &str, present: &[(String, Span)]) {
        // Written but empty: point at it.
        if let Some((_, span)) = present.iter().find(|(s, _)| s == name) {
            let d = if name == "end" {
                Diagnostic::new(Code::E2019, *span, "`end` has no condition")
                    .label("no `condition` inside")
                    .help("add a `condition` with `when:` and `outcome:` to `end`")
            } else {
                Diagnostic::new(Code::E2001, *span, format!("`{name}` is empty"))
                    .label(format!("no `{}` inside", name.trim_end_matches('s')))
                    .help(format!(
                        "add an `{}` to `{name}`",
                        name.trim_end_matches('s')
                    ))
            };
            self.push(d);
            return;
        }
        let rank = |s: &str| SECTION_WORDS.iter().position(|w| *w == s);
        let mine = rank(name);
        let next = present
            .iter()
            .find(|(s, _)| rank(s) > mine)
            .map(|(s, span)| (s.clone(), *span));
        let (span, label) = match next {
            Some((s, span)) => (span, format!("`{name}` belongs above `{s}`")),
            None => (self.end_of_file(), format!("`{name}` belongs here")),
        };
        if name == "end" {
            self.push(
                Diagnostic::new(Code::E2019, span, "`end` has no condition")
                    .label(label)
                    .note("the `end` section is missing")
                    .help(
                        "add an `end` section with a `condition` that has `when:` and `outcome:`",
                    ),
            );
            return;
        }
        self.push(
            Diagnostic::new(Code::E2001, span, format!("missing section `{name}`"))
                .label(label)
                .help(format!("add the `{name}` section")),
        );
    }

    /// The empty span just after the last character of the file that is
    /// not white space.
    fn end_of_file(&self) -> Span {
        for (i, line) in self.lines.iter().enumerate().rev() {
            let trimmed = line.trim_end();
            if !trimmed.is_empty() {
                let line_no = u32::try_from(i).unwrap_or(0).saturating_add(1);
                let col = u32::try_from(trimmed.chars().count())
                    .unwrap_or(0)
                    .saturating_add(1);
                return Span::point(line_no, col);
            }
        }
        Span::default()
    }

    /// Declarations: params, components, board, zones.
    pub(super) fn check_declarations(&mut self) {
        let p = self.p;
        for param in &p.params {
            self.check_param(param);
        }
        for component in &p.components {
            match component {
                Component::Enum(_) => {}
                Component::Counter(c) => {
                    if let Some(per) = &c.per {
                        let span = self.per_span(c.span.get(), per);
                        self.per_type(per, span);
                    }
                    for e in [&c.min, &c.max, &c.default] {
                        self.constant(e, &[], &Ty::Int);
                    }
                }
                Component::Token(t) => {
                    if let Some(copies) = &t.copies {
                        self.constant(copies, &[], &Ty::Int);
                    }
                    self.check_start(&t.start);
                }
                Component::Card(c) => {
                    for field in &c.fields {
                        self.int_bounds(&field.ty);
                    }
                    let fields: Vec<(String, Ty)> =
                        self.fields.get(&c.name).cloned().unwrap_or_default();
                    if let Some(copies) = &c.copies {
                        self.constant(copies, &fields, &Ty::Int);
                    }
                    self.check_start(&c.start);
                }
            }
        }
        for board in &p.board {
            match board {
                Board::Graph(g) => {
                    for edge_type in &g.edges {
                        for edge in &edge_type.edges {
                            self.check_edge(&g.name, &edge.name, &edge.a, &edge.b, edge.span.get());
                        }
                    }
                }
                Board::Grid(g) => {
                    self.constant(&g.width, &[], &Ty::Int);
                    self.constant(&g.height, &[], &Ty::Int);
                }
            }
        }
        for zone in &p.zones {
            let decl = zone.span.get();
            if let Some(per) = &zone.per {
                let span = self.per_span(decl, per);
                self.per_type(per, span);
            }
            let vis_span = self.loc.value_after(decl, "visibility").unwrap_or(decl);
            match zone.visibility.as_str() {
                "public" | "hidden" => {}
                "owner" => {
                    if zone.per.as_deref() != Some("player") {
                        let (label, help) = match &zone.per {
                            Some(per) => (
                                format!("`{}` is `per {per}`", zone.name),
                                "use `public` or `hidden`, or declare the zone `per player`",
                            ),
                            None => (
                                format!("`{}` is one zone without an owner", zone.name),
                                "add `per player` to the zone, or use `public` or `hidden`",
                            ),
                        };
                        self.push(
                            Diagnostic::new(
                                Code::E2011,
                                vis_span,
                                "`owner` visibility needs a zone `per player`",
                            )
                            .label(label)
                            .help(help),
                        );
                    }
                }
                other => {
                    let d = Diagnostic::new(
                        Code::E2002,
                        vis_span,
                        format!("unknown visibility `{other}`"),
                    )
                    .label("not a visibility");
                    let d = self.did_you_mean(
                        d,
                        other,
                        &["public".into(), "owner".into(), "hidden".into()],
                        "use `public`, `owner` or `hidden`",
                    );
                    self.push(d);
                }
            }
        }
    }

    /// The span of the `per` key word inside a declaration.
    fn per_span(&self, decl: Span, per: &str) -> Span {
        self.loc
            .after_keyword(decl, "per")
            .unwrap_or_else(|| self.loc.name_or(decl, per))
    }

    fn check_param(&mut self, param: &crate::ast::Param) {
        let env = crate::consteval::ConstEnv::new(self.p, 1);
        let default = env.eval(&param.default).ok();
        match &param.ty {
            Type::BoolType { .. } => {
                if !matches!(default, Some(crate::consteval::ConstValue::Bool(_))) {
                    self.push(
                        Diagnostic::new(
                            Code::E2008,
                            param.default.span(),
                            "expected `bool`, found `int`",
                        )
                        .label("the default of a `bool` param")
                        .help("write `true` or `false`"),
                    );
                }
            }
            Type::IntType { min, max, span } => {
                let (Ok(lo), Ok(hi)) = (env.int(min), env.int(max)) else {
                    return;
                };
                if lo > hi {
                    self.push(
                        Diagnostic::new(
                            Code::E2014,
                            span.get(),
                            format!("empty range `{lo} to {hi}`"),
                        )
                        .label("the first bound is above the second")
                        .help("make the range `A to B` with A <= B and put the default inside it"),
                    );
                    return;
                }
                match default {
                    Some(crate::consteval::ConstValue::Int(d)) => {
                        if d < lo || d > hi {
                            self.push(
                                Diagnostic::new(
                                    Code::E2014,
                                    param.default.span(),
                                    format!("default `{d}` is outside `{lo} to {hi}`"),
                                )
                                .label("outside the range")
                                .help("make the range `A to B` with A <= B and put the default inside it"),
                            );
                        }
                    }
                    _ => self.push(
                        Diagnostic::new(
                            Code::E2008,
                            param.default.span(),
                            "expected `int`, found `bool`",
                        )
                        .label("the default of an `int` param")
                        .help(format!("write a number from {lo} to {hi}")),
                    ),
                }
            }
            Type::NamedType { span, .. } => {
                self.push(
                    Diagnostic::new(Code::E2005, span.get(), "a param is `int A to B` or `bool`")
                        .label("not a param type")
                        .help("use `int A to B` or `bool`"),
                );
            }
        }
    }

    /// The bounds of `int A to B` are constant `int`s.
    fn int_bounds(&mut self, ty: &Type) {
        if let Type::IntType { min, max, .. } = ty {
            self.constant(min, &[], &Ty::Int);
            self.constant(max, &[], &Ty::Int);
        }
    }

    /// A constant position (section 6.5): `E2013` for anything that is not
    /// constant, `E2008` for the wrong type.
    pub(super) fn constant(&mut self, e: &Expr, fields: &[(String, Ty)], want: &Ty) -> Ty {
        let mut sc = Scope::new(Ctx::Const);
        sc.locals.extend(fields.iter().map(|(name, ty)| Local {
            name: name.clone(),
            ty: ty.clone(),
            per_key: true,
        }));
        self.expect(e, &sc, want)
    }

    /// `start:`: a fixed zone instance that is not `per player` (`E2023`).
    fn check_start(&mut self, start: &crate::ast::ZoneRef) {
        let sym = self.syms.get(&start.zone).map(|d| d.sym.clone());
        let Some(Sym::Zone(info)) = sym else {
            let span = Validator::head(start.span.get(), &start.zone);
            self.unknown_zone(&start.zone, span);
            return;
        };
        self.used.insert(start.zone.clone());
        if info.per.as_deref() == Some("player") {
            self.push(
                Diagnostic::new(
                    Code::E2023,
                    start.span.get(),
                    format!("invalid start zone `{}`", start.zone),
                )
                .label(format!("`{}` is `per player`", start.zone))
                .help("start in a zone without `per player` and `deal` from it in `setup`"),
            );
            return;
        }
        let sc = Scope::new(Ctx::Const);
        // Keys follow the zone (`E2009`) and are constant (`E2013`).
        self.zone_ref(start, &sc);
    }

    fn check_edge(&mut self, graph: &str, name: &str, a: &str, b: &str, span: Span) {
        let node_of_graph = |v: &Validator<'_>, n: &str| match v.syms.get(n).map(|d| &d.sym) {
            Some(Sym::NodeValue(t)) => matches!(
                v.syms.get(t).map(|d| &d.sym),
                Some(Sym::NodeType(g)) if g == graph
            ),
            _ => false,
        };
        let label = if a == b {
            Some(format!("both ends are `{a}`"))
        } else if !node_of_graph(self, a) {
            Some(format!("`{a}` is not a node of graph `{graph}`"))
        } else if !node_of_graph(self, b) {
            Some(format!("`{b}` is not a node of graph `{graph}`"))
        } else {
            None
        };
        if let Some(label) = label {
            let span = self.loc.name_or(span, name);
            self.push(
                Diagnostic::new(Code::E2031, span, format!("invalid edge `{name}`"))
                    .label(label)
                    .help("join two different nodes of this graph"),
            );
        }
    }

    /// Setup, turn, actions, triggers, end, scoring, invariants.
    pub(super) fn check_rules(&mut self) {
        let p = self.p;
        let mut sc = Scope::new(Ctx::Setup);
        self.stmts(&p.setup, &mut sc, Block::Setup);
        self.check_steps();
        for action in &p.actions {
            let mut sc = Scope::new(Ctx::Action);
            self.action_params(&action.params, &mut sc);
            for r in &action.require {
                self.cond(&r.expr, &sc, CondKind::Require);
            }
            if let Some(cost) = &action.cost {
                self.stmts(cost, &mut sc, Block::Cost);
            }
            if let Some(effect) = &action.effect {
                self.stmts(effect, &mut sc, Block::Effect);
            }
        }
        for trigger in &p.triggers {
            let mut sc = Scope::new(Ctx::Trigger);
            self.bind_per(&mut sc, trigger.per.as_deref(), trigger.span.get());
            self.check_event(trigger);
            if let Some(when) = &trigger.when {
                self.cond(when, &sc, CondKind::When);
            }
            self.stmts(&trigger.effect, &mut sc, Block::Effect);
        }
        for condition in &p.end {
            let mut sc = Scope::new(Ctx::Condition);
            self.bind_per(&mut sc, condition.per.as_deref(), condition.span.get());
            self.cond(&condition.when, &sc, CondKind::When);
            self.check_outcome(&condition.outcome, &sc);
        }
        if let Some(scoring) = &p.scoring {
            if let Some(body) = &scoring.final_block {
                let mut sc = Scope::new(Ctx::Final);
                self.stmts(body, &mut sc, Block::Final);
            }
            let spans = self.loc.list_after(scoring.span.get(), "rank_by");
            for (i, name) in scoring.rank_by.iter().enumerate() {
                let span = spans.get(i).copied().unwrap_or(scoring.span.get());
                let sym = self.syms.get(name).map(|d| d.sym.clone());
                match sym {
                    Some(Sym::Counter(Some(per))) if per == "player" => {
                        self.used.insert(name.clone());
                    }
                    Some(_) => {
                        self.used.insert(name.clone());
                        self.push(
                            Diagnostic::new(
                                Code::E2025,
                                span,
                                format!("`rank_by` entry `{name}` is not a `per player` counter"),
                            )
                            .label("players are ranked by their own counters")
                            .help("list counters declared as `counter <name> per player`"),
                        );
                    }
                    None => {
                        let d =
                            Diagnostic::new(Code::E2002, span, format!("unknown name `{name}`"))
                                .label("not declared");
                        let candidates = self
                            .names_where(|s| matches!(s, Sym::Counter(Some(p)) if p == "player"));
                        let d = self.did_you_mean(
                            d,
                            name,
                            &candidates,
                            "list counters declared as `counter <name> per player`",
                        );
                        self.push(d);
                    }
                }
            }
        }
        for invariant in &p.invariants {
            let sc = Scope::new(Ctx::Invariant);
            self.cond(&invariant.expr, &sc, CondKind::Invariant);
        }
    }

    /// Action parameters: finite types with constant ranges, and locals of
    /// the whole action.
    fn action_params(&mut self, params: &[Field], sc: &mut Scope) {
        for field in params {
            let ty = self.type_of(&field.ty);
            self.int_bounds(&field.ty);
            let span = Validator::head(field.span.get(), &field.name);
            self.bind_local(sc, &field.name, ty, span);
        }
    }

    /// The `per` key of a condition or trigger is a value in its body
    /// (section 6.2).
    fn bind_per(&mut self, sc: &mut Scope, per: Option<&str>, decl: Span) {
        let Some(per) = per else {
            return;
        };
        let span = self.per_span(decl, per);
        let ty = self.per_type(per, span);
        sc.locals.push(Local {
            name: per.to_owned(),
            ty,
            per_key: true,
        });
    }

    fn check_event(&mut self, trigger: &crate::ast::Trigger) {
        let on = &trigger.on;
        if on.event != "emptied" {
            let span = Validator::head(on.span.get(), &on.event);
            let d = Diagnostic::new(Code::E2002, span, format!("unknown event `{}`", on.event))
                .label("not an event");
            let d = self.did_you_mean(
                d,
                &on.event,
                &["emptied".into()],
                "use `on: emptied(<zone>)`",
            );
            self.push(d);
            return;
        }
        let zone = &on.zone;
        let sym = self.syms.get(&zone.zone).map(|d| d.sym.clone());
        let Some(Sym::Zone(info)) = sym else {
            let span = Validator::head(zone.span.get(), &zone.zone);
            self.unknown_zone(&zone.zone, span);
            return;
        };
        self.used.insert(zone.zone.clone());
        let by_own_key = matches!(
            (&zone.key, trigger.per.as_deref()),
            (Some(Expr::Name { name, .. }), Some(per)) if name == per
        );
        if by_own_key {
            // The key is the trigger's own `per` value: it must be of the
            // zone's key type (`E2008`), and the zone must have a key.
            let mut sc = Scope::new(Ctx::Trigger);
            if let Some(per) = trigger.per.as_deref() {
                sc.locals.push(Local {
                    name: per.to_owned(),
                    ty: self.per_key_type(per),
                    per_key: true,
                });
            }
            self.zone_ref(zone, &sc);
            return;
        }
        let fixed = match (&zone.key, &info.per) {
            (None, None) => true,
            (Some(k), Some(_)) => self.is_constant(k),
            _ => false,
        };
        if fixed {
            let sc = Scope::new(Ctx::Const);
            self.zone_ref(zone, &sc);
            return;
        }
        self.push(
            Diagnostic::new(Code::E2038, zone.span.get(), "`emptied` needs a fixed zone instance")
                .label("not one zone instance")
                .help(format!(
                    "name a zone, a zone with a constant key, or a zone keyed by the trigger's `per` key: `on: emptied({})`",
                    zone.zone
                )),
        );
    }

    fn check_outcome(&mut self, outcome: &crate::ast::Outcome, sc: &Scope) {
        let span = outcome.span.get();
        match (outcome.kind.as_str(), &outcome.player) {
            ("win" | "lose", Some(p)) => {
                self.expect(p, sc, &Ty::Player);
            }
            ("win" | "lose", None) => {
                let kind = &outcome.kind;
                self.push(
                    Diagnostic::new(Code::E2009, span, format!("`{kind}` takes a player"))
                        .label("no player")
                        .help(format!(
                            "write `{kind}(<player>)`, for example `{kind}(actor)`"
                        )),
                );
            }
            ("draw" | "by_score", Some(p)) => {
                self.expr(p, sc);
                let kind = &outcome.kind;
                self.push(
                    Diagnostic::new(Code::E2009, span, format!("`{kind}` takes no argument"))
                        .label("no argument here")
                        .help(format!("write `outcome: {kind}`")),
                );
            }
            ("by_score", None) => {
                if self.p.scoring.is_none() {
                    self.push(
                        Diagnostic::new(Code::E2026, span, "`by_score` needs a `scoring` section")
                            .label("nothing to rank the players by")
                            .help("add a `scoring` section with `rank_by:`"),
                    );
                }
            }
            ("draw", None) => {}
            (other, _) => {
                let span = Validator::head(span, other);
                let d = Diagnostic::new(Code::E2002, span, format!("unknown outcome `{other}`"))
                    .label("not an outcome");
                let d = self.did_you_mean(
                    d,
                    other,
                    &[
                        "win".into(),
                        "lose".into(),
                        "draw".into(),
                        "by_score".into(),
                    ],
                    "use `win(p)`, `lose(p)`, `draw` or `by_score`",
                );
                self.push(d);
            }
        }
    }

    /// `choose:` names actions, each once per step (`E2004`, `E2024`).
    fn check_steps(&mut self) {
        let Some(turn) = &self.p.turn else {
            return;
        };
        for step in &turn.steps {
            let spans = self.loc.list_after(step.span.get(), "choose");
            for (i, name) in step.choose.iter().enumerate() {
                let span = spans.get(i).copied().unwrap_or(step.span.get());
                let earlier = step.choose.iter().take(i).any(|n| n == name);
                if earlier {
                    let mut d = Diagnostic::new(
                        Code::E2024,
                        span,
                        format!("`{name}` is listed twice in step `{}`", step.name),
                    )
                    .label(format!("second `{name}`"))
                    .help(format!("remove the second `{name}`"));
                    if let Some(from) = self.loc.end_of_word_before(span)
                        && spans.get(i).is_some()
                    {
                        d = d.suggest(from.to(span), "");
                    }
                    self.push(d);
                    continue;
                }
                let sym = self.syms.get(name).map(|d| d.sym.clone());
                if sym == Some(Sym::Action) {
                    self.used.insert(name.clone());
                    continue;
                }
                let d = Diagnostic::new(Code::E2004, span, format!("unknown action `{name}`"))
                    .label("no action with this name");
                let actions = self.names_where(|s| *s == Sym::Action);
                let otherwise = format!(
                    "declare `action {name}` in `actions`, or fix the name in `choose` or `otherwise`"
                );
                let d = self.did_you_mean(d, name, &actions, &otherwise);
                self.push(d);
            }
        }
    }

    /// `E2017`, `E2018`, `W2102`: analyses of the whole file, skipped when
    /// a name is unresolved (US-104 brief, "Bez kaskad").
    pub(super) fn check_whole_file(&mut self) {
        if self.unresolved {
            return;
        }
        let p = self.p;
        for zone in &p.zones {
            if !self.sources.contains(&zone.name) {
                let span = self.loc.name_or(zone.span.get(), &zone.name);
                self.push(
                    Diagnostic::new(
                        Code::E2017,
                        span,
                        format!("zone `{}` has no source", zone.name),
                    )
                    .label("no component ever gets here")
                    .help(format!(
                        "give a component `start: {}`, move components into it, or remove the zone",
                        zone.name
                    )),
                );
            }
        }
        let offered: Vec<&String> = p
            .turn
            .iter()
            .flat_map(|t| t.steps.iter())
            .flat_map(|s| s.choose.iter())
            .collect();
        // Without a `turn` section (`E2001`) no action is offered; saying so
        // for each action would only repeat that error.
        let turn_exists = p.turn.is_some();
        for action in p.actions.iter().filter(|_| turn_exists) {
            if !offered.contains(&&action.name) {
                let span = self.loc.name_or(action.span.get(), &action.name);
                self.push(
                    Diagnostic::new(
                        Code::E2018,
                        span,
                        format!("action `{}` is never offered in any step", action.name),
                    )
                    .label("no step chooses it")
                    .help(format!(
                        "add `{}` to the `choose:` of a step, or remove the action",
                        action.name
                    )),
                );
            }
        }
        let mut unused: Vec<(String, &'static str, Span)> = Vec::new();
        for param in &p.params {
            unused.push((param.name.clone(), "param", param.span.get()));
        }
        for component in &p.components {
            match component {
                Component::Enum(e) => {
                    let value_used = e.values.iter().any(|v| self.used.contains(v));
                    if !value_used {
                        unused.push((e.name.clone(), "enum", e.span.get()));
                    }
                }
                Component::Counter(c) => unused.push((c.name.clone(), "counter", c.span.get())),
                _ => {}
            }
        }
        for zone in &p.zones {
            unused.push((zone.name.clone(), "zone", zone.span.get()));
        }
        for (name, kind, decl) in unused {
            if self.used.contains(&name) {
                continue;
            }
            let span = self.loc.name_or(decl, &name);
            self.push(
                Diagnostic::new(Code::W2102, span, format!("{kind} `{name}` is never used"))
                    .label("not used anywhere")
                    .help(format!("use `{name}` or remove it")),
            );
        }
    }

    /// `true` when the expression is constant (section 6.5), without
    /// reporting anything.
    pub(super) fn is_constant(&self, e: &Expr) -> bool {
        match e {
            Expr::Int { .. } | Expr::Bool { .. } => true,
            Expr::Name { name, .. } => matches!(
                self.syms.get(name).map(|d| &d.sym),
                Some(Sym::Param(_) | Sym::EnumValue(_) | Sym::NodeValue(_) | Sym::EdgeValue(_))
            ),
            Expr::Call { callee, args, .. } => match callee.as_str() {
                "count" => {
                    matches!(args.as_slice(), [Expr::Name { name, .. }] if name == "players")
                }
                "min" | "max" => args.iter().all(|a| self.is_constant(a)),
                _ => false,
            },
            Expr::Paren { expr, .. } => self.is_constant(expr),
            Expr::Unary { operand, .. } => self.is_constant(operand),
            Expr::Binary { left, right, .. } => self.is_constant(left) && self.is_constant(right),
            Expr::InRange {
                value, min, max, ..
            } => self.is_constant(value) && self.is_constant(min) && self.is_constant(max),
            _ => false,
        }
    }
}
