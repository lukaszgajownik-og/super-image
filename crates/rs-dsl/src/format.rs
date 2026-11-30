//! The formatter (US-103): the canonical text of section 3.10 for an AST.
//!
//! [`format`] writes exactly one text for each [`Program`]. For an AST that
//! [`crate::parse`] returned, `parse(format(p)) == p` (equality without
//! spans, section 13.1) and the text is in canonical form, so formatting it
//! again changes nothing. A file that is already in canonical form comes
//! back byte for byte.
//!
//! The formatter works in two steps. First it turns the AST into a small
//! layout tree of [`Item`]s: one item per line-level thing of the grammar (a
//! section, a declaration, a property, a statement, a `require` condition),
//! each with the lines that go before it (blank line, comments, doc comment,
//! `@assume`), the text of its first line and the block it opens. Then
//! [`Writer`] decides the layout of section 3.10 for each item: one-line
//! blocks, lists on one line or broken, trailing comments. New constructs
//! (US-208) only need a new builder; the layout rules stay in one place.
//!
//! The AST keeps parentheses ([`Expr::Paren`]), so the formatter does not
//! add or remove any for an AST from the parser. For an AST built by other
//! means (for example read from JSON) it adds the parentheses that the
//! precedence of section 4.4 needs, so the text keeps the meaning of the
//! tree.

use std::collections::BTreeMap;

use crate::ast::{
    Action, Amount, Assign, AssignOp, Assume, BinaryOp, Board, Component, Condition, EdgeType,
    Expr, Field, For, Goal, GoalOp, GoalUnit, GoalValue, GridDecl, If, Invariant, MetricArg,
    MetricValue, Param, Program, PropertyTrivia, PropertyTriviaMap, Require, SectionTrivia, Step,
    Stmt, Trigger, Trivia, Type, UnaryOp, Zone, ZoneRef,
};
use crate::diagnostic::Diagnostic;

/// The width, in columns (Unicode scalar values), that a line may take
/// before a block is written over several lines or a list or row is broken
/// (section 3.10). Indentation counts, comments do not.
pub const MAX_WIDTH: usize = 100;

/// One level of indentation (section 3.10).
const INDENT: &str = "  ";

/// The canonical text of `program` (section 3.10): LF line ends, a final
/// newline, two spaces of indentation.
///
/// For an AST from [`crate::parse`], `parse(format(p)) == p` and
/// `format(parse(format(p))) == format(p)`. The function never fails and
/// never panics; for an AST that no source text can produce (a name that is
/// not an identifier, a comment with a line break), the text may not parse.
///
/// ```
/// let source = "dsl 0\nplayers{count:2}\n";
/// let program = rs_dsl::parse(source).unwrap();
/// assert_eq!(rs_dsl::format(&program), "dsl 0\n\nplayers {\n  count: 2\n}\n");
/// ```
pub fn format(program: &Program) -> String {
    let mut writer = Writer::default();
    writer.program(program);
    writer.out
}

/// Parses `source` and returns its canonical text; the first parse error
/// otherwise (section 15.1).
pub fn format_source(source: &str) -> Result<String, Diagnostic> {
    crate::parse(source).map(|program| format(&program))
}

// ---------------------------------------------------------------------------
// The layout tree.
// ---------------------------------------------------------------------------

/// The lines written above an item, in the order the parser reads them
/// (section 4.1 `prefix`): a blank line, `//` comments, the doc comment,
/// `@assume` lines.
#[derive(Default)]
struct Lead {
    blank: bool,
    comments: Vec<String>,
    doc: Option<String>,
    assume: Vec<(String, String)>,
}

impl Lead {
    /// Nothing above the item but possibly a blank line: the condition for
    /// an item inside a one-line block (section 3.10).
    fn is_plain(&self) -> bool {
        self.comments.is_empty() && self.doc.is_none() && self.assume.is_empty()
    }
}

/// How a list is written when it does not fit on one line (section 3.10).
#[derive(Clone, Copy)]
enum ListStyle {
    /// `name(a, b)`: one element per line, trailing comma, `)` on its own
    /// line (card fields, action parameters).
    Parens,
    /// `name { a, b }`: one element per line, trailing comma, `}` on its own
    /// line (enum values, node names).
    Braces,
    /// `key: a, b`: broken after each comma, continuation lines indented one
    /// level (`choose:`, `rank_by:`).
    Lines,
    /// `key: a, b`: a row, filled up to the width and broken after a comma
    /// where the next value does not fit (edges).
    Fill,
}

/// A list in the first line of an item.
struct List {
    style: ListStyle,
    elems: Vec<String>,
}

/// The first line of an item: `before`, a list, `after`.
struct Head {
    before: String,
    list: Option<List>,
    after: String,
}

impl Head {
    fn text(before: String) -> Self {
        Self {
            before,
            list: None,
            after: String::new(),
        }
    }

    fn list(before: String, style: ListStyle, elems: Vec<String>) -> Self {
        Self {
            before,
            list: Some(List { style, elems }),
            after: String::new(),
        }
    }

    /// The head on one line.
    fn flat(&self) -> String {
        let mut s = self.before.clone();
        if let Some(list) = &self.list {
            let joined = list.elems.join(", ");
            match list.style {
                ListStyle::Parens => {
                    s.push('(');
                    s.push_str(&joined);
                    s.push(')');
                }
                ListStyle::Braces => {
                    s.push_str(" { ");
                    s.push_str(&joined);
                    s.push_str(" }");
                }
                ListStyle::Lines | ListStyle::Fill => {
                    if !joined.is_empty() {
                        s.push(' ');
                        s.push_str(&joined);
                    }
                }
            }
        }
        s.push_str(&self.after);
        s
    }
}

/// What a block holds, for the one-line rule of section 3.10.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    /// A section block: always multi-line.
    Section,
    /// `setup`, `cost`, `effect`, `final`, `if`, `else`, `for`: always
    /// multi-line.
    Statements,
    /// Any other block: one line when it has one plain item that fits.
    Other,
}

/// A `{ ... }` block.
struct Block {
    kind: BlockKind,
    items: Vec<Item>,
    end_comments: Vec<String>,
}

impl Block {
    fn new(kind: BlockKind, items: Vec<Item>, end_comments: &[String]) -> Self {
        Self {
            kind,
            items,
            end_comments: end_comments.to_vec(),
        }
    }

    /// The text between `{ ` and ` }` when the block may be one line.
    fn inline(&self) -> Option<String> {
        if self.kind != BlockKind::Other || !self.end_comments.is_empty() {
            return None;
        }
        match self.items.as_slice() {
            [only] => only.flat(),
            _ => None,
        }
    }
}

/// One line-level item.
struct Item {
    lead: Lead,
    head: Head,
    block: Option<Block>,
    /// Further blocks of the same item: `else if c` and `else` of an `if`.
    more: Vec<(String, Block)>,
    /// The comment at the end of the first line, or after `{` of a
    /// multi-line block (section 13.1).
    trailing: Option<String>,
}

impl Item {
    fn new(lead: Lead, head: Head, trailing: Option<String>) -> Self {
        Self {
            lead,
            head,
            block: None,
            more: Vec::new(),
            trailing,
        }
    }

    fn with_block(mut self, block: Block) -> Self {
        self.block = Some(block);
        self
    }

    /// The item on one line, inside a one-line block: no comment,
    /// annotation or doc comment, and every block it opens one line too.
    fn flat(&self) -> Option<String> {
        if !self.lead.is_plain() || self.trailing.is_some() || !self.more.is_empty() {
            return None;
        }
        self.one_line()
    }

    /// The whole item on one line, if its block may be one line.
    fn one_line(&self) -> Option<String> {
        if !self.more.is_empty() {
            return None;
        }
        let head = self.head.flat();
        match &self.block {
            None => Some(head),
            Some(block) => block.inline().map(|inner| format!("{head} {{ {inner} }}")),
        }
    }
}

// ---------------------------------------------------------------------------
// Writing the layout tree.
// ---------------------------------------------------------------------------

/// Columns of a text: Unicode scalar values (section 1).
fn width(text: &str) -> usize {
    text.chars().count()
}

/// `text` fits on a line at `depth` (section 3.10).
fn fits(depth: usize, text: &str) -> bool {
    depth
        .saturating_mul(INDENT.len())
        .saturating_add(width(text))
        <= MAX_WIDTH
}

/// A string literal with the escapes of section 3.8.
fn quoted(text: &str) -> String {
    let mut s = String::with_capacity(text.len().saturating_add(2));
    s.push('"');
    for c in text.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            other => s.push(other),
        }
    }
    s.push('"');
    s
}

#[derive(Default)]
struct Writer {
    out: String,
}

impl Writer {
    /// One line at `depth`, with a trailing comment two spaces after it.
    fn line(&mut self, depth: usize, text: &str, comment: Option<&str>) {
        for _ in 0..depth {
            self.out.push_str(INDENT);
        }
        self.out.push_str(text);
        if let Some(c) = comment {
            self.out.push_str("  //");
            self.out.push_str(c);
        }
        self.out.push('\n');
    }

    fn blank(&mut self) {
        self.out.push('\n');
    }

    fn comments(&mut self, depth: usize, comments: &[String]) {
        for c in comments {
            self.line(depth, &format!("//{c}"), None);
        }
    }

    fn lead(&mut self, depth: usize, lead: &Lead, first: bool) {
        // No blank line directly after `{` (section 3.3).
        if lead.blank && !first {
            self.blank();
        }
        self.comments(depth, &lead.comments);
        if let Some(doc) = &lead.doc {
            for text in doc.split('\n') {
                if text.is_empty() {
                    self.line(depth, "///", None);
                } else {
                    self.line(depth, &format!("/// {text}"), None);
                }
            }
        }
        for (id, text) in &lead.assume {
            self.line(depth, &format!("@assume {id} {}", quoted(text)), None);
        }
    }

    fn item(&mut self, depth: usize, item: &Item, first: bool) {
        self.lead(depth, &item.lead, first);
        let trailing = item.trailing.as_deref();
        if let Some(text) = item.one_line()
            && (fits(depth, &text) || (item.block.is_none() && item.head.list.is_none()))
        {
            self.line(depth, &text, trailing);
            return;
        }
        let tail = if item.block.is_some() { " {" } else { "" };
        let flat = format!("{}{tail}", item.head.flat());
        if item.head.list.is_none() || fits(depth, &flat) {
            self.line(depth, &flat, trailing);
        } else {
            self.broken_head(depth, &item.head, tail, trailing);
        }
        if let Some(block) = &item.block {
            self.block_body(depth.saturating_add(1), block);
            for (text, more) in &item.more {
                self.line(depth, &format!("}} {text} {{"), None);
                self.block_body(depth.saturating_add(1), more);
            }
            self.line(depth, "}", None);
        }
    }

    fn block_body(&mut self, depth: usize, block: &Block) {
        for (i, item) in block.items.iter().enumerate() {
            self.item(depth, item, i == 0);
        }
        self.comments(depth, &block.end_comments);
    }

    /// A head whose list does not fit on one line (section 3.10). The
    /// trailing comment goes on the last line: after `,` or `(` a line end
    /// is not a token, so a comment there would belong to no place.
    fn broken_head(&mut self, depth: usize, head: &Head, tail: &str, trailing: Option<&str>) {
        let Some(list) = &head.list else {
            self.line(depth, &format!("{}{tail}", head.flat()), trailing);
            return;
        };
        let inner = depth.saturating_add(1);
        let end = format!("{}{tail}", head.after);
        match list.style {
            ListStyle::Parens | ListStyle::Braces => {
                let (open, close) = match list.style {
                    ListStyle::Parens => ("(", ")"),
                    _ => (" {", "}"),
                };
                self.line(depth, &format!("{}{open}", head.before), None);
                for e in &list.elems {
                    self.line(inner, &format!("{e},"), None);
                }
                self.line(depth, &format!("{close}{end}"), trailing);
            }
            ListStyle::Lines => {
                let last = list.elems.len().saturating_sub(1);
                let mut line_depth = depth;
                let mut prefix = format!("{} ", head.before);
                for (i, e) in list.elems.iter().enumerate() {
                    if i == last {
                        self.line(line_depth, &format!("{prefix}{e}{end}"), trailing);
                    } else {
                        self.line(line_depth, &format!("{prefix}{e},"), None);
                    }
                    line_depth = inner;
                    prefix.clear();
                }
                if list.elems.is_empty() {
                    self.line(depth, &format!("{}{end}", head.before), trailing);
                }
            }
            ListStyle::Fill => {
                let last = list.elems.len().saturating_sub(1);
                let mut line_depth = depth;
                let mut current = head.before.clone();
                for (i, e) in list.elems.iter().enumerate() {
                    let suffix = if i == last { end.as_str() } else { "," };
                    let joined = format!("{current} {e}{suffix}");
                    if i == 0 || fits(line_depth, &joined) {
                        current = joined;
                    } else {
                        self.line(line_depth, &current, None);
                        line_depth = inner;
                        current = format!("{e}{suffix}");
                    }
                }
                if list.elems.is_empty() {
                    current.push_str(&end);
                }
                self.line(line_depth, &current, trailing);
            }
        }
    }

    fn program(&mut self, p: &Program) {
        self.comments(0, &p.header_comments);
        self.line(
            0,
            &format!("dsl {}", p.dsl),
            p.header_trailing_comment.as_deref(),
        );
        for section in sections(p) {
            // Sections are separated by one blank line (section 3.10).
            self.blank();
            self.item(0, &section, true);
        }
        if !p.end_comments.is_empty() {
            self.blank();
            self.comments(0, &p.end_comments);
        }
    }
}

// ---------------------------------------------------------------------------
// From the AST to the layout tree.
// ---------------------------------------------------------------------------

fn assumes(assume: &[Assume]) -> Vec<(String, String)> {
    assume
        .iter()
        .map(|a| (a.id.clone(), a.text.clone()))
        .collect()
}

/// The lead of a node with trivia fields.
fn lead(doc: Option<&String>, trivia: &Trivia) -> Lead {
    Lead {
        blank: trivia.blank_line_before,
        comments: trivia.comments.clone(),
        doc: doc.cloned(),
        assume: assumes(&trivia.assume),
    }
}

/// An item for a declaration or statement node.
fn node_item(doc: Option<&String>, trivia: &Trivia, head: Head) -> Item {
    Item::new(lead(doc, trivia), head, trivia.trailing_comment.clone())
}

/// The trivia of a property or sub-block in `property_trivia`.
struct Prop<'a> {
    trivia: Option<&'a PropertyTrivia>,
}

impl<'a> Prop<'a> {
    fn of(map: &'a PropertyTriviaMap, key: &str) -> Self {
        Self {
            trivia: map.get(key),
        }
    }

    fn present(&self) -> bool {
        self.trivia.is_some()
    }

    fn lead(&self) -> Lead {
        self.trivia
            .map(|t| lead(None, &t.trivia))
            .unwrap_or_default()
    }

    fn trailing(&self) -> Option<String> {
        self.trivia.and_then(|t| t.trivia.trailing_comment.clone())
    }

    fn end_comments(&self) -> &'a [String] {
        self.trivia
            .and_then(|t| t.end_comments.as_deref())
            .unwrap_or(&[])
    }

    /// `key: value` on one line.
    fn item(&self, head: Head) -> Item {
        Item::new(self.lead(), head, self.trailing())
    }

    /// A sub-block (`require`, `cost`, `effect`, `final`).
    fn block(&self, keyword: &str, kind: BlockKind, items: Vec<Item>) -> Item {
        self.item(Head::text(keyword.to_owned()))
            .with_block(Block::new(kind, items, self.end_comments()))
    }
}

/// A section item. Its blank line is written by the program (section 3.10).
fn section_item(
    trivia: &BTreeMap<String, SectionTrivia>,
    name: &str,
    head: String,
    items: Vec<Item>,
) -> Item {
    let t = trivia.get(name);
    let mut lead = t.map(|t| lead(None, &t.trivia)).unwrap_or_default();
    lead.blank = false;
    let end: &[String] = t.map(|t| t.end_comments.as_slice()).unwrap_or(&[]);
    Item::new(
        lead,
        Head::text(head),
        t.and_then(|t| t.trivia.trailing_comment.clone()),
    )
    .with_block(Block::new(BlockKind::Section, items, end))
}

/// The sections of a program in the order of section 5.1. An empty list
/// section is left out unless comments are attached to it (section 3.10).
fn sections(p: &Program) -> Vec<Item> {
    let t = &p.section_trivia;
    let mut out = Vec::new();
    let list = |name: &str, items: Vec<Item>, out: &mut Vec<Item>| {
        if !items.is_empty() || t.contains_key(name) {
            out.push(section_item(t, name, name.to_owned(), items));
        }
    };
    if let Some(game) = &p.game {
        let mut item = section_item(
            t,
            "game",
            format!("game {}", game.name),
            vec![
                Prop::of(&game.property_trivia, "title")
                    .item(Head::text(format!("title: {}", quoted(&game.title)))),
            ],
        );
        item.lead.doc.clone_from(&game.doc);
        let mut assume = assumes(&game.assume);
        assume.append(&mut item.lead.assume);
        item.lead.assume = assume;
        out.push(item);
    }
    list("params", p.params.iter().map(param).collect(), &mut out);
    if let Some(players) = &p.players {
        let count = if players.min == players.max {
            int_u64(players.min)
        } else {
            format!("{} to {}", int_u64(players.min), int_u64(players.max))
        };
        let count =
            Prop::of(&players.property_trivia, "count").item(Head::text(format!("count: {count}")));
        out.push(section_item(
            t,
            "players",
            "players".to_owned(),
            vec![count],
        ));
    }
    list(
        "components",
        p.components.iter().map(component).collect(),
        &mut out,
    );
    list("board", p.board.iter().map(board).collect(), &mut out);
    list("zones", p.zones.iter().map(zone).collect(), &mut out);
    list("setup", stmts(&p.setup), &mut out);
    if let Some(turn) = &p.turn {
        let mut items = vec![
            Prop::of(&turn.property_trivia, "order")
                .item(Head::text(format!("order: {}", turn.order))),
        ];
        items.extend(turn.steps.iter().map(step));
        out.push(section_item(t, "turn", "turn".to_owned(), items));
    }
    list("actions", p.actions.iter().map(action).collect(), &mut out);
    list(
        "triggers",
        p.triggers.iter().map(trigger).collect(),
        &mut out,
    );
    list("end", p.end.iter().map(condition).collect(), &mut out);
    if let Some(scoring) = &p.scoring {
        let mut items = Vec::new();
        let fin = Prop::of(&scoring.property_trivia, "final");
        if let Some(body) = &scoring.final_block {
            items.push(fin.block("final", BlockKind::Statements, stmts(body)));
        }
        items.push(
            Prop::of(&scoring.property_trivia, "rank_by").item(Head::list(
                "rank_by:".to_owned(),
                ListStyle::Lines,
                scoring.rank_by.clone(),
            )),
        );
        out.push(section_item(t, "scoring", "scoring".to_owned(), items));
    }
    list(
        "invariants",
        p.invariants.iter().map(invariant).collect(),
        &mut out,
    );
    list("goals", p.goals.iter().map(goal).collect(), &mut out);
    out
}

fn param(p: &Param) -> Item {
    let head = format!("param {}: {} = {}", p.name, ty(&p.ty), expr(&p.default));
    node_item(p.doc.as_ref(), &p.trivia, Head::text(head))
}

fn fields(fields: &[Field]) -> Vec<String> {
    fields
        .iter()
        .map(|f| format!("{}: {}", f.name, ty(&f.ty)))
        .collect()
}

/// `copies:` and `start:` of a token or card.
fn component_props(map: &PropertyTriviaMap, copies: Option<&Expr>, start: &ZoneRef) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(c) = copies {
        items.push(Prop::of(map, "copies").item(Head::text(format!("copies: {}", expr(c)))));
    }
    items.push(Prop::of(map, "start").item(Head::text(format!("start: {}", zone_ref(start)))));
    items
}

fn component(c: &Component) -> Item {
    match c {
        Component::Enum(d) => node_item(
            d.doc.as_ref(),
            &d.trivia,
            Head::list(
                format!("enum {}", d.name),
                ListStyle::Braces,
                d.values.clone(),
            ),
        ),
        Component::Token(d) => node_item(
            d.doc.as_ref(),
            &d.trivia,
            Head::text(format!("token {}", d.name)),
        )
        .with_block(Block::new(
            BlockKind::Other,
            component_props(&d.property_trivia, d.copies.as_ref(), &d.start),
            &d.end_comments,
        )),
        Component::Card(d) => node_item(
            d.doc.as_ref(),
            &d.trivia,
            Head::list(
                format!("card {}", d.name),
                ListStyle::Parens,
                fields(&d.fields),
            ),
        )
        .with_block(Block::new(
            BlockKind::Other,
            component_props(&d.property_trivia, d.copies.as_ref(), &d.start),
            &d.end_comments,
        )),
        Component::Counter(d) => {
            let per = d
                .per
                .as_ref()
                .map(|k| format!(" per {k}"))
                .unwrap_or_default();
            let head = format!(
                "counter {}{per}: int {} to {} = {}",
                d.name,
                arith(&d.min),
                arith(&d.max),
                arith(&d.default)
            );
            node_item(d.doc.as_ref(), &d.trivia, Head::text(head))
        }
    }
}

fn board(b: &Board) -> Item {
    match b {
        Board::Graph(g) => {
            let mut items: Vec<Item> = g
                .nodes
                .iter()
                .map(|n| {
                    node_item(
                        n.doc.as_ref(),
                        &n.trivia,
                        Head::list(
                            format!("node {}", n.name),
                            ListStyle::Braces,
                            n.values.clone(),
                        ),
                    )
                })
                .collect();
            items.extend(g.edges.iter().map(edge_type));
            node_item(
                g.doc.as_ref(),
                &g.trivia,
                Head::text(format!("graph {}", g.name)),
            )
            .with_block(Block::new(BlockKind::Other, items, &g.end_comments))
        }
        Board::Grid(g) => grid(g),
    }
}

fn edge_type(e: &EdgeType) -> Item {
    let edges = e
        .edges
        .iter()
        .map(|row| {
            node_item(
                row.doc.as_ref(),
                &row.trivia,
                Head::list(
                    format!("{}:", row.name),
                    ListStyle::Fill,
                    vec![row.a.clone(), row.b.clone()],
                ),
            )
        })
        .collect();
    node_item(
        e.doc.as_ref(),
        &e.trivia,
        Head::text(format!("edge {}", e.name)),
    )
    .with_block(Block::new(BlockKind::Other, edges, &e.end_comments))
}

fn grid(g: &GridDecl) -> Item {
    let map = &g.property_trivia;
    let items = vec![
        Prop::of(map, "cell").item(Head::text(format!("cell {}", g.cell))),
        Prop::of(map, "width").item(Head::text(format!("width: {}", arith(&g.width)))),
        Prop::of(map, "height").item(Head::text(format!("height: {}", arith(&g.height)))),
    ];
    node_item(
        g.doc.as_ref(),
        &g.trivia,
        Head::text(format!("grid {}", g.name)),
    )
    .with_block(Block::new(BlockKind::Other, items, &g.end_comments))
}

fn zone(z: &Zone) -> Item {
    let map = &z.property_trivia;
    let mut items =
        vec![Prop::of(map, "visibility").item(Head::text(format!("visibility: {}", z.visibility)))];
    // `ordered: false` is the default and is not written, unless comments
    // are attached to it (section 3.10).
    let ordered = Prop::of(map, "ordered");
    if z.ordered || ordered.present() {
        items.push(ordered.item(Head::text(format!("ordered: {}", z.ordered))));
    }
    let per = z
        .per
        .as_ref()
        .map(|k| format!(" per {k}"))
        .unwrap_or_default();
    node_item(
        z.doc.as_ref(),
        &z.trivia,
        Head::text(format!("zone {}{per}", z.name)),
    )
    .with_block(Block::new(BlockKind::Other, items, &z.end_comments))
}

fn step(s: &Step) -> Item {
    let choose = Prop::of(&s.property_trivia, "choose").item(Head::list(
        "choose:".to_owned(),
        ListStyle::Lines,
        s.choose.clone(),
    ));
    node_item(
        s.doc.as_ref(),
        &s.trivia,
        Head::text(format!("step {}", s.name)),
    )
    .with_block(Block::new(BlockKind::Other, vec![choose], &s.end_comments))
}

fn require_item(r: &Require) -> Item {
    node_item(None, &r.trivia, Head::text(expr(&r.expr)))
}

fn action(a: &Action) -> Item {
    let map = &a.property_trivia;
    let mut items = Vec::new();
    let require = Prop::of(map, "require");
    if !a.require.is_empty() || require.present() {
        items.push(require.block(
            "require",
            BlockKind::Other,
            a.require.iter().map(require_item).collect(),
        ));
    }
    // An empty `cost` or `effect` block is kept: the AST tells it from an
    // absent one (section 3.10).
    if let Some(body) = &a.cost {
        items.push(Prop::of(map, "cost").block("cost", BlockKind::Statements, stmts(body)));
    }
    if let Some(body) = &a.effect {
        items.push(Prop::of(map, "effect").block("effect", BlockKind::Statements, stmts(body)));
    }
    let name = format!("action {}", a.name);
    let head = if a.params.is_empty() {
        Head::text(name)
    } else {
        Head::list(name, ListStyle::Parens, fields(&a.params))
    };
    node_item(a.doc.as_ref(), &a.trivia, head).with_block(Block::new(
        BlockKind::Other,
        items,
        &a.end_comments,
    ))
}

fn trigger(t: &Trigger) -> Item {
    let map = &t.property_trivia;
    let mut items = vec![Prop::of(map, "on").item(Head::text(format!(
        "on: {}({})",
        t.on.event,
        zone_ref(&t.on.zone)
    )))];
    if let Some(when) = &t.when {
        items.push(Prop::of(map, "when").item(Head::text(format!("when: {}", expr(when)))));
    }
    items.push(Prop::of(map, "effect").block("effect", BlockKind::Statements, stmts(&t.effect)));
    let per = t
        .per
        .as_ref()
        .map(|k| format!(" per {k}"))
        .unwrap_or_default();
    node_item(
        t.doc.as_ref(),
        &t.trivia,
        Head::text(format!("trigger {}{per}", t.name)),
    )
    .with_block(Block::new(BlockKind::Other, items, &t.end_comments))
}

fn condition(c: &Condition) -> Item {
    let map = &c.property_trivia;
    let outcome = match &c.outcome.player {
        Some(p) => format!("{}({})", c.outcome.kind, expr(p)),
        None => c.outcome.kind.clone(),
    };
    let items = vec![
        Prop::of(map, "when").item(Head::text(format!("when: {}", expr(&c.when)))),
        Prop::of(map, "outcome").item(Head::text(format!("outcome: {outcome}"))),
    ];
    let per = c
        .per
        .as_ref()
        .map(|k| format!(" per {k}"))
        .unwrap_or_default();
    node_item(
        c.doc.as_ref(),
        &c.trivia,
        Head::text(format!("condition {}{per}", c.name)),
    )
    .with_block(Block::new(BlockKind::Other, items, &c.end_comments))
}

fn invariant(i: &Invariant) -> Item {
    let head = format!("invariant {}: {}", i.name, expr(&i.expr));
    node_item(i.doc.as_ref(), &i.trivia, Head::text(head))
}

fn goal_value(v: &GoalValue) -> String {
    let unit = match v.unit {
        None => "",
        Some(GoalUnit::Percent) => "%",
        Some(GoalUnit::Pp) => "pp",
    };
    format!("{}{unit}", int(v.value))
}

fn metric_arg(a: &MetricArg) -> String {
    let value = match &a.value {
        Some(MetricValue::Name(n)) => n.clone(),
        Some(MetricValue::Value(v)) => goal_value(v),
        None => String::new(),
    };
    match (&a.name, a.value.is_some()) {
        (Some(name), true) => format!("{name}: {value}"),
        (Some(name), false) => name.clone(),
        (None, _) => value,
    }
}

fn goal(g: &Goal) -> Item {
    let mut metric = g.metric.name.clone();
    if !g.metric.args.is_empty() {
        let args: Vec<String> = g.metric.args.iter().map(metric_arg).collect();
        metric = format!("{metric}({})", args.join(", "));
    }
    let value = |v: &Option<GoalValue>| v.as_ref().map(goal_value).unwrap_or_default();
    let test = match g.op {
        GoalOp::In => format!("in {} to {}", value(&g.min), value(&g.max)),
        op => format!("{} {}", goal_op(op), value(&g.value)),
    };
    let head = format!("goal {}: {metric} {test}", g.name);
    node_item(g.doc.as_ref(), &g.trivia, Head::text(head))
}

const fn goal_op(op: GoalOp) -> &'static str {
    match op {
        GoalOp::Eq => "==",
        GoalOp::Ne => "!=",
        GoalOp::Lt => "<",
        GoalOp::Le => "<=",
        GoalOp::Gt => ">",
        GoalOp::Ge => ">=",
        GoalOp::In => "in",
    }
}

// -- statements ---------------------------------------------------------------

fn stmts(body: &[Stmt]) -> Vec<Item> {
    body.iter().map(stmt).collect()
}

fn amount(a: &Amount) -> String {
    match a {
        Amount::All => "all".to_owned(),
        Amount::Expr(e) => arith(e),
    }
}

fn stmt(s: &Stmt) -> Item {
    match s {
        Stmt::Move(m) => {
            let bottom = if m.bottom { "bottom of " } else { "" };
            let head = format!(
                "move {} from {} to {bottom}{}",
                amount(&m.amount),
                zone_ref(&m.from),
                zone_ref(&m.to)
            );
            node_item(None, &m.trivia, Head::text(head))
        }
        Stmt::Deal(d) => {
            let head = format!(
                "deal {} from {} to {}",
                amount(&d.amount),
                zone_ref(&d.from),
                d.to
            );
            node_item(None, &d.trivia, Head::text(head))
        }
        Stmt::Shuffle(s) => node_item(
            None,
            &s.trivia,
            Head::text(format!("shuffle {}", zone_ref(&s.zone))),
        ),
        Stmt::Let(l) => node_item(
            None,
            &l.trivia,
            Head::text(format!("let {} = {}", l.name, expr(&l.value))),
        ),
        Stmt::LetRoll(l) => node_item(
            None,
            &l.trivia,
            Head::text(format!(
                "let {} = roll {} to {}",
                l.name,
                arith(&l.min),
                arith(&l.max)
            )),
        ),
        Stmt::Assign(a) => assign(a),
        Stmt::If(i) => if_stmt(i),
        Stmt::For(f) => for_stmt(f),
    }
}

fn assign(a: &Assign) -> Item {
    let op = match a.op {
        AssignOp::Set => "=",
        AssignOp::Add => "+=",
        AssignOp::Sub => "-=",
    };
    let target = match &a.target.key {
        Some(k) => format!("{}({})", a.target.name, expr(k)),
        None => a.target.name.clone(),
    };
    node_item(
        None,
        &a.trivia,
        Head::text(format!("{target} {op} {}", expr(&a.value))),
    )
}

fn if_stmt(i: &If) -> Item {
    let mut branches = i.branches.iter();
    let (head, block) = match branches.next() {
        Some(b) => (
            format!("if {}", expr(&b.cond)),
            Block::new(BlockKind::Statements, stmts(&b.body), &b.end_comments),
        ),
        None => (
            "if".to_owned(),
            Block::new(BlockKind::Statements, Vec::new(), &[]),
        ),
    };
    let mut item = node_item(None, &i.trivia, Head::text(head)).with_block(block);
    for b in branches {
        item.more.push((
            format!("else if {}", expr(&b.cond)),
            Block::new(BlockKind::Statements, stmts(&b.body), &b.end_comments),
        ));
    }
    if let Some(e) = &i.else_branch {
        item.more.push((
            "else".to_owned(),
            Block::new(BlockKind::Statements, stmts(&e.body), &e.end_comments),
        ));
    }
    item
}

fn for_stmt(f: &For) -> Item {
    node_item(
        None,
        &f.trivia,
        Head::text(format!("for {} in {}", f.var, set_expr(&f.over))),
    )
    .with_block(Block::new(
        BlockKind::Statements,
        stmts(&f.body),
        &f.end_comments,
    ))
}

// -- expressions --------------------------------------------------------------

/// How tightly an expression binds (section 4.4), loosest first. An operand
/// that binds more loosely than its position needs is put in parentheses.
mod level {
    pub const OR: u8 = 1;
    pub const AND: u8 = 2;
    pub const NOT: u8 = 3;
    pub const CMP: u8 = 4;
    pub const ADD: u8 = 5;
    pub const MUL: u8 = 6;
    pub const NEG: u8 = 7;
    pub const POSTFIX: u8 = 8;
}

fn binds(e: &Expr) -> u8 {
    match e {
        Expr::Int { value, .. } if *value < 0 => level::NEG,
        Expr::Int { .. }
        | Expr::Bool { .. }
        | Expr::Name { .. }
        | Expr::Call { .. }
        | Expr::Comprehension { .. }
        | Expr::Attr { .. }
        | Expr::Paren { .. } => level::POSTFIX,
        Expr::Unary {
            op: UnaryOp::Neg, ..
        } => level::NEG,
        Expr::Unary {
            op: UnaryOp::Not, ..
        } => level::NOT,
        Expr::Binary { op, .. } => match op {
            BinaryOp::Or => level::OR,
            BinaryOp::And => level::AND,
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => level::CMP,
            BinaryOp::Add | BinaryOp::Sub => level::ADD,
            BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => level::MUL,
        },
        Expr::InRange { .. } => level::CMP,
        // A range is only a set (`for`, comprehensions): see `set_expr`.
        Expr::Range { .. } => 0,
    }
}

/// An expression in a position of the grammar rule `expr`.
fn expr(e: &Expr) -> String {
    let mut s = String::new();
    write_expr(&mut s, e, level::OR);
    s
}

/// An expression in a position of the grammar rule `arith`.
fn arith(e: &Expr) -> String {
    let mut s = String::new();
    write_expr(&mut s, e, level::ADD);
    s
}

/// `set_expr`: `arith` or `arith to arith`.
fn set_expr(e: &Expr) -> String {
    let mut s = String::new();
    write_set(&mut s, e);
    s
}

fn write_set(s: &mut String, e: &Expr) {
    if let Expr::Range { min, max, .. } = e {
        write_expr(s, min, level::ADD);
        s.push_str(" to ");
        write_expr(s, max, level::ADD);
    } else {
        write_expr(s, e, level::ADD);
    }
}

/// Writes `e` where the grammar needs at least binding `min`.
fn write_expr(s: &mut String, e: &Expr, min: u8) {
    if binds(e) < min {
        s.push('(');
        write_bare(s, e);
        s.push(')');
    } else {
        write_bare(s, e);
    }
}

/// An operand of `and` or `or`: a chain of the same operator continues to
/// the left without parentheses (section 4.4).
fn write_chain_left(s: &mut String, e: &Expr, op: BinaryOp) {
    match e {
        Expr::Binary { op: inner, .. } if *inner == op => write_bare(s, e),
        _ => write_expr(s, e, level::NOT),
    }
}

fn write_bare(s: &mut String, e: &Expr) {
    match e {
        Expr::Int { value, .. } => s.push_str(&int(*value)),
        Expr::Bool { value, .. } => s.push_str(if *value { "true" } else { "false" }),
        Expr::Name { name, .. } => s.push_str(name),
        Expr::Call { callee, args, .. } => {
            s.push_str(callee);
            s.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    s.push_str(", ");
                }
                write_expr(s, a, level::OR);
            }
            s.push(')');
        }
        Expr::Comprehension {
            callee,
            body,
            var,
            over,
            ..
        } => {
            s.push_str(callee);
            s.push('(');
            write_expr(s, body, level::OR);
            s.push_str(" for ");
            s.push_str(var);
            s.push_str(" in ");
            write_set(s, over);
            s.push(')');
        }
        Expr::Attr { object, attr, .. } => {
            write_expr(s, object, level::POSTFIX);
            s.push('.');
            s.push_str(attr);
        }
        Expr::Unary { op, operand, .. } => match op {
            UnaryOp::Neg => {
                s.push('-');
                write_expr(s, operand, level::NEG);
            }
            UnaryOp::Not => {
                s.push_str("not ");
                write_expr(s, operand, level::NOT);
            }
        },
        Expr::Binary {
            op, left, right, ..
        } => {
            let (left_min, right_min) = match binds(e) {
                level::OR | level::AND => (None, level::NOT),
                level::CMP => (Some(level::ADD), level::ADD),
                level::ADD => (Some(level::ADD), level::MUL),
                _ => (Some(level::MUL), level::NEG),
            };
            match left_min {
                Some(min) => write_expr(s, left, min),
                None => write_chain_left(s, left, *op),
            }
            s.push(' ');
            s.push_str(op.as_str());
            s.push(' ');
            write_expr(s, right, right_min);
        }
        Expr::InRange {
            value, min, max, ..
        } => {
            write_expr(s, value, level::ADD);
            s.push_str(" in ");
            write_expr(s, min, level::ADD);
            s.push_str(" to ");
            write_expr(s, max, level::ADD);
        }
        Expr::Range { .. } => write_set(s, e),
        Expr::Paren { expr, .. } => {
            s.push('(');
            write_expr(s, expr, level::OR);
            s.push(')');
        }
    }
}

fn ty(t: &Type) -> String {
    match t {
        Type::IntType { min, max, .. } => format!("int {} to {}", arith(min), arith(max)),
        Type::BoolType { .. } => "bool".to_owned(),
        Type::NamedType { name, .. } => name.clone(),
    }
}

fn zone_ref(z: &ZoneRef) -> String {
    match &z.key {
        Some(k) => format!("{}({})", z.zone, expr(k)),
        None => z.zone.clone(),
    }
}

/// Digits of `n` grouped by three with `_` from 1_000 up (section 3.10).
fn grouped(digits: &str) -> String {
    let len = digits.chars().count();
    let mut s = String::with_capacity(len.saturating_add(len / 3));
    for (i, c) in digits.chars().enumerate() {
        let left = len.saturating_sub(i);
        if i > 0 && left % 3 == 0 {
            s.push('_');
        }
        s.push(c);
    }
    s
}

/// An integer literal (section 3.10): digits grouped by three from 1_000 up.
fn int(value: i64) -> String {
    let digits = grouped(&value.unsigned_abs().to_string());
    if value < 0 {
        format!("-{digits}")
    } else {
        digits
    }
}

fn int_u64(value: u64) -> String {
    grouped(&value.to_string())
}

#[cfg(test)]
mod tests {
    use super::{format, grouped, int};

    // US-103 D-5: integer literals are grouped by three from 1_000 up.
    #[test]
    fn integers_are_grouped_by_thousands() {
        assert_eq!(int(0), "0");
        assert_eq!(int(999), "999");
        assert_eq!(int(1000), "1_000");
        assert_eq!(int(2000), "2_000");
        assert_eq!(int(100_000), "100_000");
        assert_eq!(int(-1000), "-1_000");
        assert_eq!(int(i64::MIN), "-9_223_372_036_854_775_808");
        assert_eq!(grouped("9007199254740991"), "9_007_199_254_740_991");
    }

    // US-103 D-5: the header alone.
    #[test]
    fn header_only() {
        let p = crate::parse("dsl 0").unwrap();
        assert_eq!(format(&p), "dsl 0\n");
    }
}
