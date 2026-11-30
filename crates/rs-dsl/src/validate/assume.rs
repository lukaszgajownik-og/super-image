//! `@assume` (section 3.5): unique ids (`E2030`) and one warning `W2101`
//! for each, with a note naming the item it applies to (US-104 brief,
//! section 4).

use std::collections::BTreeMap;

use crate::ast::{Assume, Board, Component, PropertyTriviaMap, Stmt, Trivia};
use crate::diagnostic::{Code, Diagnostic};
use crate::span::Span;

use super::Validator;

/// One `@assume` and what it applies to: "`choose`", "the `for`
/// statement", "action `take`".
struct Found<'a> {
    assume: &'a Assume,
    item: String,
}

impl Validator<'_> {
    pub(super) fn check_assumptions(&mut self) {
        let mut found: Vec<Found<'_>> = Vec::new();
        collect(self.p, &mut found);
        let mut first: BTreeMap<&str, u32> = BTreeMap::new();
        for f in &found {
            let span = marker(f.assume);
            if let Some(line) = first.get(f.assume.id.as_str()) {
                self.push(
                    Diagnostic::new(
                        Code::E2030,
                        span,
                        format!("duplicate assumption id `{}`", f.assume.id),
                    )
                    .label(format!("`{}` is already used at line {line}", f.assume.id))
                    .help("give the new assumption the next unused number"),
                );
            } else {
                first.insert(&f.assume.id, span.line);
            }
            let whole = f.assume.span.get();
            let mut d = Diagnostic::new(
                Code::W2101,
                span,
                format!("unresolved assumption `{}`", f.assume.id),
            )
            .label("not confirmed yet");
            if !whole.is_unknown() {
                d = d.note(format!(
                    "it applies to {} at line {}",
                    f.item,
                    item_line(f.assume, &found)
                ));
            }
            d = d.help("delete this line to confirm it, or change the rule below it");
            self.push(d);
        }
    }
}

/// `@assume A1`: from `@` to the end of the id.
fn marker(assume: &Assume) -> Span {
    let span = assume.span.get();
    if span.is_unknown() {
        return span;
    }
    let len =
        u32::try_from("@assume ".len().saturating_add(assume.id.chars().count())).unwrap_or(0);
    Span::new(
        span.line,
        span.column,
        span.line,
        span.column.saturating_add(len),
    )
}

/// The item is on the line after the last `@assume` above it (an
/// annotation stands directly above its item, section 3.5).
fn item_line(assume: &Assume, all: &[Found<'_>]) -> u32 {
    let mut line = assume.span.get().line;
    loop {
        let next = line.saturating_add(1);
        let stacked = all.iter().any(|f| f.assume.span.get().line == next);
        if !stacked {
            return next;
        }
        line = next;
    }
}

fn add<'a>(out: &mut Vec<Found<'a>>, assumes: &'a [Assume], item: &str) {
    for assume in assumes {
        out.push(Found {
            assume,
            item: item.to_owned(),
        });
    }
}

fn add_props<'a>(out: &mut Vec<Found<'a>>, props: &'a PropertyTriviaMap) {
    for (key, trivia) in props {
        add(out, &trivia.trivia.assume, &format!("`{key}`"));
    }
}

fn decl<'a>(out: &mut Vec<Found<'a>>, trivia: &'a Trivia, kind: &str, name: &str) {
    add(out, &trivia.assume, &format!("{kind} `{name}`"));
}

fn collect<'a>(p: &'a crate::ast::Program, out: &mut Vec<Found<'a>>) {
    for (section, trivia) in &p.section_trivia {
        add(
            out,
            &trivia.trivia.assume,
            &format!("the `{section}` section"),
        );
    }
    if let Some(game) = &p.game {
        add(out, &game.assume, &format!("game `{}`", game.name));
        add_props(out, &game.property_trivia);
    }
    for param in &p.params {
        decl(out, &param.trivia, "param", &param.name);
    }
    if let Some(players) = &p.players {
        add_props(out, &players.property_trivia);
    }
    for component in &p.components {
        match component {
            Component::Enum(e) => decl(out, &e.trivia, "enum", &e.name),
            Component::Token(t) => {
                decl(out, &t.trivia, "token", &t.name);
                add_props(out, &t.property_trivia);
            }
            Component::Card(c) => {
                decl(out, &c.trivia, "card", &c.name);
                add_props(out, &c.property_trivia);
            }
            Component::Counter(c) => decl(out, &c.trivia, "counter", &c.name),
        }
    }
    for board in &p.board {
        match board {
            Board::Graph(g) => {
                decl(out, &g.trivia, "graph", &g.name);
                for node in &g.nodes {
                    decl(out, &node.trivia, "node type", &node.name);
                }
                for edge_type in &g.edges {
                    decl(out, &edge_type.trivia, "edge type", &edge_type.name);
                    for edge in &edge_type.edges {
                        decl(out, &edge.trivia, "edge", &edge.name);
                    }
                }
            }
            Board::Grid(g) => {
                decl(out, &g.trivia, "grid", &g.name);
                add_props(out, &g.property_trivia);
            }
        }
    }
    for zone in &p.zones {
        decl(out, &zone.trivia, "zone", &zone.name);
        add_props(out, &zone.property_trivia);
    }
    stmts(&p.setup, out);
    if let Some(turn) = &p.turn {
        add_props(out, &turn.property_trivia);
        for step in &turn.steps {
            decl(out, &step.trivia, "step", &step.name);
            add_props(out, &step.property_trivia);
        }
    }
    for action in &p.actions {
        decl(out, &action.trivia, "action", &action.name);
        add_props(out, &action.property_trivia);
        for r in &action.require {
            add(out, &r.trivia.assume, "the condition");
        }
        for block in action.cost.iter().chain(action.effect.iter()) {
            stmts(block, out);
        }
    }
    for trigger in &p.triggers {
        decl(out, &trigger.trivia, "trigger", &trigger.name);
        add_props(out, &trigger.property_trivia);
        stmts(&trigger.effect, out);
    }
    for condition in &p.end {
        decl(out, &condition.trivia, "condition", &condition.name);
        add_props(out, &condition.property_trivia);
    }
    if let Some(scoring) = &p.scoring {
        add_props(out, &scoring.property_trivia);
        if let Some(body) = &scoring.final_block {
            stmts(body, out);
        }
    }
    for invariant in &p.invariants {
        decl(out, &invariant.trivia, "invariant", &invariant.name);
    }
    for goal in &p.goals {
        decl(out, &goal.trivia, "goal", &goal.name);
    }
}

fn stmts<'a>(body: &'a [Stmt], out: &mut Vec<Found<'a>>) {
    for s in body {
        let (trivia, item) = match s {
            Stmt::Move(m) => (&m.trivia, "the `move` statement"),
            Stmt::Deal(d) => (&d.trivia, "the `deal` statement"),
            Stmt::Shuffle(x) => (&x.trivia, "the `shuffle` statement"),
            Stmt::Let(x) => (&x.trivia, "the `let` statement"),
            Stmt::LetRoll(x) => (&x.trivia, "the `let` statement"),
            Stmt::Assign(x) => (&x.trivia, "the assignment"),
            Stmt::If(x) => (&x.trivia, "the `if` statement"),
            Stmt::For(x) => (&x.trivia, "the `for` statement"),
        };
        add(out, &trivia.assume, item);
        match s {
            Stmt::If(i) => {
                for b in &i.branches {
                    stmts(&b.body, out);
                }
                if let Some(e) = &i.else_branch {
                    stmts(&e.body, out);
                }
            }
            Stmt::For(f) => stmts(&f.body, out),
            _ => {}
        }
    }
}
