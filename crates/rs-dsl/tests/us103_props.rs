//! US-103 D-5: property tests of the formatter.
//!
//! - **Generated programs.** Random ASTs with every construct of v0 that
//!   rs-dsl reads, trivia in every place (blank lines, comments, doc
//!   comments, `@assume`, trailing and end comments), long names that make
//!   lists and blocks break, and expressions without the parentheses that
//!   precedence needs. `format` gives text that parses back to the same
//!   tree (up to the `paren` nodes it had to add), and formatting that tree
//!   again gives the same text.
//! - **Layout mutations** of canonical files (indentation, spaces, tabs,
//!   line breaks after commas, one-line blocks joined or split, blank lines
//!   after `{` and before `}`) change no AST, so the formatter gives the
//!   canonical file back byte for byte.
//! - **Trivia mutations** (blank lines and comments anywhere) of Nim, War
//!   and the parser fixtures: `parse(format(x)) == parse(x)` and
//!   `format(format(x)) == format(x)`.

mod tester_common;

use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use rs_dsl::ast::*;
use rs_dsl::{format, format_source, parse};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Checks.
// ---------------------------------------------------------------------------

/// The AST as JSON without spans and without `paren` nodes.
fn without_parens(v: &Value) -> Value {
    match v {
        Value::Object(map) if map.get("node") == Some(&Value::from("paren")) => {
            without_parens(&map["expr"])
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| k.as_str() != "span")
                .map(|(k, x)| (k.clone(), without_parens(x)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_parens).collect()),
        other => other.clone(),
    }
}

/// Layout rules of section 3.10 that can be checked line by line.
fn layout_problems(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !text.ends_with('\n') || text.ends_with("\n\n") {
        problems.push("not exactly one final newline".to_owned());
    }
    let lines: Vec<&str> = text.split('\n').collect();
    for (i, line) in lines.iter().enumerate() {
        let code = !line.contains("//") && !line.contains('"');
        if code && (line.contains('\t') || *line != line.trim_end()) {
            problems.push(format!("line {}: tab or trailing whitespace", i + 1));
        }
        if (line.len() - line.trim_start().len()) % 2 == 1 {
            problems.push(format!("line {}: odd indentation", i + 1));
        }
        if line.is_empty() && i > 0 {
            let before = lines[i - 1];
            if before.is_empty() && i + 1 < lines.len() {
                problems.push(format!("line {}: two blank lines", i + 1));
            }
            if before.ends_with('{') && !before.contains("//") {
                problems.push(format!("line {}: blank line after `{{`", i + 1));
            }
            if lines
                .get(i + 1)
                .is_some_and(|l| l.trim_start().starts_with('}'))
            {
                problems.push(format!("line {}: blank line before `}}`", i + 1));
            }
        }
    }
    problems
}

// ---------------------------------------------------------------------------
// Generated programs.
// ---------------------------------------------------------------------------

/// Words that are not identifiers: the keywords of section 3.7 and the
/// words that start an error at the start of a statement (section 4.3).
const RESERVED: &[&str] = &[
    "dsl",
    "game",
    "params",
    "players",
    "components",
    "board",
    "zones",
    "setup",
    "turn",
    "actions",
    "procedures",
    "triggers",
    "end",
    "scoring",
    "invariants",
    "goals",
    "param",
    "enum",
    "table",
    "token",
    "card",
    "faces",
    "counter",
    "graph",
    "node",
    "edge",
    "grid",
    "cell",
    "zone",
    "step",
    "action",
    "procedure",
    "trigger",
    "condition",
    "invariant",
    "goal",
    "per",
    "require",
    "cost",
    "effect",
    "final",
    "move",
    "deal",
    "shuffle",
    "let",
    "roll",
    "if",
    "else",
    "for",
    "in",
    "from",
    "to",
    "bottom",
    "of",
    "all",
    "do",
    "and",
    "or",
    "not",
    "mod",
    "true",
    "false",
    "int",
    "bool",
    "elif",
    "elsif",
    "elseif",
    "while",
    "loop",
    "break",
    "continue",
];

fn ident() -> BoxedStrategy<String> {
    prop_oneof![
        4 => prop::sample::select(vec!["a", "b", "x", "heap", "pile", "score", "red", "p", "main"])
            .prop_map(str::to_owned),
        1 => "[a-z][a-z0-9_]{0,40}"
            .prop_filter("not a keyword", |s| !RESERVED.contains(&s.as_str())),
    ]
    .boxed()
}

/// The names of a list (enum values, `choose:`, ...): long enough, often
/// enough, that the list does not fit on one line (section 3.10).
fn names() -> BoxedStrategy<Vec<String>> {
    let name = prop_oneof![
        2 => ident(),
        1 => "[a-z][a-z0-9_]{15,30}"
            .prop_filter("not a keyword", |s| !RESERVED.contains(&s.as_str())),
    ];
    vec(name, 1..7).boxed()
}

/// `//` comment text, as the parser can return it: never one `/` followed
/// by another character (that would be `///` after code, `E1031`, section
/// 3.4) and never a final `\r` (not part of the text, section 3.1). Both are
/// tested directly in us103_format.rs.
fn comment() -> BoxedStrategy<String> {
    prop_oneof![
        8 => "[ a-z0-9ąé@\"\\\\{}]{0,12}",
        1 => Just("//four slashes".to_owned()),
    ]
    .boxed()
}

fn doc() -> BoxedStrategy<Option<String>> {
    option::weighted(
        0.3,
        vec("[ a-z0-9/ąé.]{0,12}", 1..3).prop_map(|l| l.join("\n")),
    )
    .boxed()
}

fn assume() -> BoxedStrategy<Assume> {
    ("[1-9][0-9]{0,2}", "[a-zA-Z0-9 \"\\\\\n\tą🎲.]{0,16}")
        .prop_map(|(n, text)| Assume {
            id: format!("A{n}"),
            text,
            span: Default::default(),
        })
        .boxed()
}

fn trivia() -> BoxedStrategy<Trivia> {
    prop_oneof![
        3 => Just(Trivia::default()),
        2 => (vec(assume(), 0..2), vec(comment(), 0..2), option::of(comment()), any::<bool>())
            .prop_map(|(assume, comments, trailing_comment, blank_line_before)| Trivia {
                assume,
                comments,
                trailing_comment,
                blank_line_before,
            }),
    ]
    .boxed()
}

/// An entry of `property_trivia`, or `None` when the parser stores none
/// (all empty). `block`: the sub-blocks, which carry `end_comments`.
fn prop_trivia(block: bool) -> BoxedStrategy<Option<PropertyTrivia>> {
    let end = if block {
        vec(comment(), 0..2).prop_map(Some).boxed()
    } else {
        Just(None).boxed()
    };
    (trivia(), end)
        .prop_map(|(trivia, end_comments)| {
            let empty_end = end_comments.as_ref().is_none_or(Vec::is_empty);
            (!trivia.is_empty() || !empty_end).then_some(PropertyTrivia {
                trivia,
                end_comments,
            })
        })
        .boxed()
}

fn put(map: &mut PropertyTriviaMap, key: &str, t: Option<PropertyTrivia>) {
    if let Some(t) = t {
        map.insert(key.to_owned(), t);
    }
}

/// The parser fixes `blank_line_before` to `false` for the first item of a
/// block (section 13.1).
fn first_without_blank(map: &mut PropertyTriviaMap, key: &str) {
    if let Some(entry) = map.get_mut(key) {
        entry.trivia.blank_line_before = false;
        if entry.trivia.is_empty() && entry.end_comments.as_ref().is_none_or(Vec::is_empty) {
            map.remove(key);
        }
    }
}

trait HasTrivia {
    fn trivia_mut(&mut self) -> &mut Trivia;
}

macro_rules! has_trivia {
    ($($t:ty),*) => {
        $(impl HasTrivia for $t {
            fn trivia_mut(&mut self) -> &mut Trivia {
                &mut self.trivia
            }
        })*
    };
}

has_trivia!(
    Param,
    EnumDecl,
    TokenDecl,
    CardDecl,
    CounterDecl,
    GraphDecl,
    GridDecl,
    NodeType,
    EdgeType,
    Edge,
    Zone,
    Step,
    Action,
    Require,
    Trigger,
    Condition,
    Invariant,
    Goal
);

impl HasTrivia for Component {
    fn trivia_mut(&mut self) -> &mut Trivia {
        match self {
            Component::Enum(d) => &mut d.trivia,
            Component::Token(d) => &mut d.trivia,
            Component::Card(d) => &mut d.trivia,
            Component::Counter(d) => &mut d.trivia,
        }
    }
}

impl HasTrivia for Board {
    fn trivia_mut(&mut self) -> &mut Trivia {
        match self {
            Board::Graph(d) => &mut d.trivia,
            Board::Grid(d) => &mut d.trivia,
        }
    }
}

impl HasTrivia for Stmt {
    fn trivia_mut(&mut self) -> &mut Trivia {
        match self {
            Stmt::Move(s) => &mut s.trivia,
            Stmt::Deal(s) => &mut s.trivia,
            Stmt::Shuffle(s) => &mut s.trivia,
            Stmt::Let(s) => &mut s.trivia,
            Stmt::LetRoll(s) => &mut s.trivia,
            Stmt::Assign(s) => &mut s.trivia,
            Stmt::If(s) => &mut s.trivia,
            Stmt::For(s) => &mut s.trivia,
        }
    }
}

fn items<T: HasTrivia + std::fmt::Debug + 'static>(
    item: BoxedStrategy<T>,
    size: std::ops::Range<usize>,
) -> BoxedStrategy<Vec<T>> {
    vec(item, size)
        .prop_map(|mut v| {
            if let Some(first) = v.first_mut() {
                first.trivia_mut().blank_line_before = false;
            }
            v
        })
        .boxed()
}

// -- expressions ----------------------------------------------------------------

fn int(value: i64) -> Expr {
    Expr::Int {
        value,
        span: Default::default(),
    }
}

fn leaf() -> BoxedStrategy<Expr> {
    prop_oneof![
        (0i64..=20).prop_map(int),
        (0i64..=9_007_199_254_740_991).prop_map(int),
        any::<bool>().prop_map(|value| Expr::Bool {
            value,
            span: Default::default()
        }),
        prop_oneof![
            ident(),
            Just("players".to_owned()),
            Just("actor".to_owned())
        ]
        .prop_map(|name| Expr::Name {
            name,
            span: Default::default()
        }),
    ]
    .boxed()
}

const BINARY: [BinaryOp; 13] = [
    BinaryOp::Or,
    BinaryOp::And,
    BinaryOp::Eq,
    BinaryOp::Ne,
    BinaryOp::Lt,
    BinaryOp::Le,
    BinaryOp::Gt,
    BinaryOp::Ge,
    BinaryOp::Add,
    BinaryOp::Sub,
    BinaryOp::Mul,
    BinaryOp::Div,
    BinaryOp::Mod,
];

/// A set: a range or an expression (section 4.3 `set_expr`).
fn set_of(e: BoxedStrategy<Expr>) -> BoxedStrategy<Expr> {
    prop_oneof![
        e.clone(),
        (e.clone(), e).prop_map(|(min, max)| Expr::Range {
            min: Box::new(min),
            max: Box::new(max),
            span: Default::default()
        }),
    ]
    .boxed()
}

/// Expressions of any shape, with or without the parentheses their
/// precedence needs. Three levels keep files below the nesting limit of
/// section 4.4 even with the parentheses the formatter adds.
fn expr() -> BoxedStrategy<Expr> {
    leaf()
        .prop_recursive(3, 24, 3, |inner| {
            prop_oneof![
                (
                    prop_oneof![ident(), Just("all".to_owned())],
                    vec(inner.clone(), 0..3)
                )
                    .prop_map(|(callee, args)| Expr::Call {
                        callee,
                        args,
                        span: Default::default()
                    }),
                (
                    prop::sample::select(vec!["all", "any", "sum", "count"]),
                    inner.clone(),
                    ident(),
                    set_of(inner.clone())
                )
                    .prop_map(|(callee, body, var, over)| Expr::Comprehension {
                        callee: callee.to_owned(),
                        body: Box::new(body),
                        var,
                        over: Box::new(over),
                        span: Default::default()
                    }),
                (inner.clone(), ident()).prop_map(|(object, attr)| Expr::Attr {
                    object: Box::new(object),
                    attr,
                    span: Default::default()
                }),
                (any::<bool>(), inner.clone()).prop_map(|(neg, operand)| Expr::Unary {
                    op: if neg { UnaryOp::Neg } else { UnaryOp::Not },
                    operand: Box::new(operand),
                    span: Default::default()
                }),
                (
                    prop::sample::select(BINARY.to_vec()),
                    inner.clone(),
                    inner.clone()
                )
                    .prop_map(|(op, left, right)| Expr::Binary {
                        op,
                        left: Box::new(left),
                        right: Box::new(right),
                        span: Default::default()
                    }),
                (inner.clone(), inner.clone(), inner.clone()).prop_map(|(value, min, max)| {
                    Expr::InRange {
                        value: Box::new(value),
                        min: Box::new(min),
                        max: Box::new(max),
                        span: Default::default(),
                    }
                }),
                inner.prop_map(|e| Expr::Paren {
                    expr: Box::new(e),
                    span: Default::default()
                }),
            ]
        })
        .boxed()
}

fn zone_ref() -> BoxedStrategy<ZoneRef> {
    (ident(), option::of(expr()))
        .prop_map(|(zone, key)| ZoneRef {
            zone,
            key,
            span: Default::default(),
        })
        .boxed()
}

fn ty() -> BoxedStrategy<Type> {
    prop_oneof![
        (expr(), expr()).prop_map(|(min, max)| Type::IntType {
            min: Box::new(min),
            max: Box::new(max),
            span: Default::default()
        }),
        Just(Type::BoolType {
            span: Default::default()
        }),
        ident().prop_map(|name| Type::NamedType {
            name,
            span: Default::default()
        }),
    ]
    .boxed()
}

fn fields(size: std::ops::Range<usize>) -> BoxedStrategy<Vec<Field>> {
    vec(
        (ident(), ty()).prop_map(|(name, ty)| Field {
            name,
            ty,
            span: Default::default(),
        }),
        size,
    )
    .boxed()
}

// -- statements -------------------------------------------------------------------

fn amount() -> BoxedStrategy<Amount> {
    prop_oneof![Just(Amount::All), expr().prop_map(Amount::Expr)].boxed()
}

fn simple_stmt() -> BoxedStrategy<Stmt> {
    prop_oneof![
        (amount(), zone_ref(), zone_ref(), any::<bool>(), trivia()).prop_map(
            |(amount, from, to, bottom, trivia)| Stmt::Move(Move {
                amount,
                from,
                to,
                bottom,
                trivia,
                span: Default::default()
            })
        ),
        (amount(), zone_ref(), ident(), trivia()).prop_map(|(amount, from, to, trivia)| {
            Stmt::Deal(Deal {
                amount,
                from,
                to,
                trivia,
                span: Default::default(),
            })
        }),
        (zone_ref(), trivia()).prop_map(|(zone, trivia)| Stmt::Shuffle(Shuffle {
            zone,
            trivia,
            span: Default::default()
        })),
        (ident(), expr(), trivia()).prop_map(|(name, value, trivia)| Stmt::Let(Let {
            name,
            value,
            trivia,
            span: Default::default()
        })),
        (ident(), expr(), expr(), trivia()).prop_map(|(name, min, max, trivia)| {
            Stmt::LetRoll(LetRoll {
                name,
                min,
                max,
                trivia,
                span: Default::default(),
            })
        }),
        (
            ident(),
            option::of(expr()),
            prop::sample::select(vec![AssignOp::Set, AssignOp::Add, AssignOp::Sub]),
            expr(),
            trivia()
        )
            .prop_map(|(name, key, op, value, trivia)| Stmt::Assign(Assign {
                target: Target {
                    name,
                    key,
                    span: Default::default()
                },
                op,
                value,
                trivia,
                span: Default::default()
            })),
    ]
    .boxed()
}

fn stmt() -> BoxedStrategy<Stmt> {
    simple_stmt()
        .prop_recursive(2, 12, 3, |inner| {
            let body = items(inner, 0..3);
            prop_oneof![
                (
                    vec((expr(), body.clone(), vec(comment(), 0..2)), 1..3),
                    option::of((body.clone(), vec(comment(), 0..2))),
                    trivia()
                )
                    .prop_map(|(branches, else_branch, trivia)| Stmt::If(If {
                        branches: branches
                            .into_iter()
                            .map(|(cond, body, end_comments)| IfBranch {
                                cond,
                                body,
                                end_comments,
                                span: Default::default()
                            })
                            .collect(),
                        else_branch: else_branch.map(|(body, end_comments)| ElseBranch {
                            body,
                            end_comments,
                            span: Default::default()
                        }),
                        trivia,
                        span: Default::default()
                    })),
                (
                    ident(),
                    set_of(expr()),
                    body,
                    vec(comment(), 0..2),
                    trivia()
                )
                    .prop_map(|(var, over, body, end_comments, trivia)| Stmt::For(
                        For {
                            var,
                            over,
                            body,
                            trivia,
                            end_comments,
                            span: Default::default()
                        }
                    )),
            ]
        })
        .boxed()
}

fn stmts(size: std::ops::Range<usize>) -> BoxedStrategy<Vec<Stmt>> {
    items(stmt(), size)
}

// -- declarations -----------------------------------------------------------------

fn signed_literal() -> BoxedStrategy<Expr> {
    prop_oneof![
        (0i64..=100_000).prop_map(int),
        (0i64..=100_000).prop_map(|v| Expr::Unary {
            op: UnaryOp::Neg,
            operand: Box::new(int(v)),
            span: Default::default()
        }),
    ]
    .boxed()
}

fn param() -> BoxedStrategy<Param> {
    let ty = prop_oneof![
        (signed_literal(), signed_literal()).prop_map(|(min, max)| Type::IntType {
            min: Box::new(min),
            max: Box::new(max),
            span: Default::default()
        }),
        Just(Type::BoolType {
            span: Default::default()
        }),
    ];
    let default = prop_oneof![
        signed_literal(),
        any::<bool>().prop_map(|value| Expr::Bool {
            value,
            span: Default::default()
        }),
    ];
    (ident(), ty, default, doc(), trivia())
        .prop_map(|(name, ty, default, doc, trivia)| Param {
            name,
            ty,
            default,
            doc,
            trivia,
            span: Default::default(),
        })
        .boxed()
}

/// `copies:` and `start:` with their trivia.
fn component_props() -> BoxedStrategy<(Option<Expr>, ZoneRef, PropertyTriviaMap)> {
    (
        option::of(expr()),
        zone_ref(),
        prop_trivia(false),
        prop_trivia(false),
    )
        .prop_map(|(copies, start, tc, ts)| {
            let mut map = PropertyTriviaMap::new();
            if copies.is_some() {
                put(&mut map, "copies", tc);
            }
            put(&mut map, "start", ts);
            first_without_blank(&mut map, if copies.is_some() { "copies" } else { "start" });
            (copies, start, map)
        })
        .boxed()
}

fn component() -> BoxedStrategy<Component> {
    prop_oneof![
        (ident(), names(), doc(), trivia()).prop_map(|(name, values, doc, trivia)| {
            Component::Enum(EnumDecl {
                name,
                values,
                doc,
                trivia,
                span: Default::default(),
            })
        }),
        (
            ident(),
            component_props(),
            doc(),
            trivia(),
            vec(comment(), 0..2)
        )
            .prop_map(
                |(name, (copies, start, property_trivia), doc, trivia, end_comments)| {
                    Component::Token(TokenDecl {
                        name,
                        copies,
                        start,
                        doc,
                        trivia,
                        end_comments,
                        property_trivia,
                        span: Default::default(),
                    })
                }
            ),
        (
            ident(),
            fields(1..4),
            component_props(),
            doc(),
            trivia(),
            vec(comment(), 0..2)
        )
            .prop_map(
                |(name, fields, (copies, start, property_trivia), doc, trivia, end_comments)| {
                    Component::Card(CardDecl {
                        name,
                        fields,
                        copies,
                        start,
                        doc,
                        trivia,
                        end_comments,
                        property_trivia,
                        span: Default::default(),
                    })
                }
            ),
        (
            ident(),
            option::of(ident()),
            expr(),
            expr(),
            expr(),
            doc(),
            trivia()
        )
            .prop_map(|(name, per, min, max, default, doc, trivia)| {
                Component::Counter(CounterDecl {
                    name,
                    per,
                    min,
                    max,
                    default,
                    doc,
                    trivia,
                    span: Default::default(),
                })
            }),
    ]
    .boxed()
}

fn board() -> BoxedStrategy<Board> {
    let node = (ident(), names(), doc(), trivia())
        .prop_map(|(name, values, doc, trivia)| NodeType {
            name,
            values,
            doc,
            trivia,
            span: Default::default(),
        })
        .boxed();
    let edge = (ident(), ident(), ident(), doc(), trivia())
        .prop_map(|(name, a, b, doc, trivia)| Edge {
            name,
            a,
            b,
            doc,
            trivia,
            span: Default::default(),
        })
        .boxed();
    let edge_type = (
        ident(),
        items(edge, 1..3),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(|(name, edges, doc, trivia, end_comments)| EdgeType {
            name,
            edges,
            doc,
            trivia,
            end_comments,
            span: Default::default(),
        })
        .boxed();
    let graph = (
        ident(),
        items(node, 1..3),
        vec(edge_type, 0..2),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(|(name, nodes, edges, doc, trivia, end_comments)| {
            Board::Graph(GraphDecl {
                name,
                nodes,
                edges,
                doc,
                trivia,
                end_comments,
                span: Default::default(),
            })
        });
    let grid = (
        (ident(), ident(), expr(), expr()),
        (prop_trivia(false), prop_trivia(false), prop_trivia(false)),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(
            |((name, cell, width, height), (tc, tw, th), doc, trivia, end_comments)| {
                let mut map = PropertyTriviaMap::new();
                put(&mut map, "cell", tc);
                put(&mut map, "width", tw);
                put(&mut map, "height", th);
                first_without_blank(&mut map, "cell");
                Board::Grid(GridDecl {
                    name,
                    cell,
                    width,
                    height,
                    doc,
                    trivia,
                    end_comments,
                    property_trivia: map,
                    span: Default::default(),
                })
            },
        );
    prop_oneof![graph, grid].boxed()
}

fn zone() -> BoxedStrategy<Zone> {
    (
        (ident(), option::of(ident()), ident(), any::<bool>()),
        (prop_trivia(false), prop_trivia(false)),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(
            |((name, per, visibility, ordered), (tv, to), doc, trivia, end_comments)| {
                let mut map = PropertyTriviaMap::new();
                put(&mut map, "visibility", tv);
                put(&mut map, "ordered", to);
                first_without_blank(&mut map, "visibility");
                Zone {
                    name,
                    per,
                    visibility,
                    ordered,
                    doc,
                    trivia,
                    end_comments,
                    property_trivia: map,
                    span: Default::default(),
                }
            },
        )
        .boxed()
}

fn step() -> BoxedStrategy<Step> {
    (
        ident(),
        names(),
        prop_trivia(false),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(|(name, choose, tc, doc, trivia, end_comments)| {
            let mut map = PropertyTriviaMap::new();
            put(&mut map, "choose", tc);
            first_without_blank(&mut map, "choose");
            Step {
                name,
                choose,
                doc,
                trivia,
                end_comments,
                property_trivia: map,
                span: Default::default(),
            }
        })
        .boxed()
}

fn action() -> BoxedStrategy<Action> {
    let require = items(
        (expr(), trivia())
            .prop_map(|(expr, trivia)| Require { expr, trivia })
            .boxed(),
        0..3,
    );
    (
        (ident(), fields(0..4), require),
        (option::of(stmts(0..3)), option::of(stmts(0..3))),
        (prop_trivia(true), prop_trivia(true), prop_trivia(true)),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(
            |((name, params, require), (cost, effect), (tr, tc, te), doc, trivia, end)| {
                let mut map = PropertyTriviaMap::new();
                put(&mut map, "require", tr);
                if cost.is_some() {
                    put(&mut map, "cost", tc);
                }
                if effect.is_some() {
                    put(&mut map, "effect", te);
                }
                // An empty `require` is written only for its trivia; if
                // they were only a blank line, it goes, and the next block
                // is the first item.
                if require.is_empty() {
                    first_without_blank(&mut map, "require");
                }
                let first = if !require.is_empty() || map.contains_key("require") {
                    "require"
                } else if cost.is_some() {
                    "cost"
                } else {
                    "effect"
                };
                first_without_blank(&mut map, first);
                Action {
                    name,
                    params,
                    require,
                    cost,
                    effect,
                    doc,
                    trivia,
                    end_comments: end,
                    property_trivia: map,
                    span: Default::default(),
                }
            },
        )
        .boxed()
}

fn trigger() -> BoxedStrategy<Trigger> {
    (
        (ident(), option::of(ident()), ident(), zone_ref()),
        (option::of(expr()), stmts(0..3)),
        (prop_trivia(false), prop_trivia(false), prop_trivia(true)),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(
            |((name, per, event, zone), (when, effect), (to, tw, te), doc, trivia, end)| {
                let mut map = PropertyTriviaMap::new();
                put(&mut map, "on", to);
                if when.is_some() {
                    put(&mut map, "when", tw);
                }
                put(&mut map, "effect", te);
                first_without_blank(&mut map, "on");
                Trigger {
                    name,
                    per,
                    on: Event {
                        event,
                        zone,
                        span: Default::default(),
                    },
                    when,
                    effect,
                    doc,
                    trivia,
                    end_comments: end,
                    property_trivia: map,
                    span: Default::default(),
                }
            },
        )
        .boxed()
}

fn condition() -> BoxedStrategy<Condition> {
    (
        (
            ident(),
            option::of(ident()),
            expr(),
            ident(),
            option::of(expr()),
        ),
        (prop_trivia(false), prop_trivia(false)),
        doc(),
        trivia(),
        vec(comment(), 0..2),
    )
        .prop_map(
            |((name, per, when, kind, player), (tw, to), doc, trivia, end)| {
                let mut map = PropertyTriviaMap::new();
                put(&mut map, "when", tw);
                put(&mut map, "outcome", to);
                first_without_blank(&mut map, "when");
                Condition {
                    name,
                    per,
                    when,
                    outcome: Outcome {
                        kind,
                        player,
                        span: Default::default(),
                    },
                    doc,
                    trivia,
                    end_comments: end,
                    property_trivia: map,
                    span: Default::default(),
                }
            },
        )
        .boxed()
}

fn goal_value() -> BoxedStrategy<GoalValue> {
    (
        -100_000i64..=100_000,
        prop::sample::select(vec![None, Some(GoalUnit::Percent), Some(GoalUnit::Pp)]),
    )
        .prop_map(|(value, unit)| GoalValue {
            value,
            unit,
            span: Default::default(),
        })
        .boxed()
}

fn goal() -> BoxedStrategy<Goal> {
    let arg = prop_oneof![
        ident().prop_map(|n| (None, Some(MetricValue::Name(n)))),
        goal_value().prop_map(|v| (None, Some(MetricValue::Value(v)))),
        (ident(), ident()).prop_map(|(k, n)| (Some(k), Some(MetricValue::Name(n)))),
        (ident(), goal_value()).prop_map(|(k, v)| (Some(k), Some(MetricValue::Value(v)))),
    ]
    .prop_map(|(name, value)| MetricArg {
        name,
        value,
        span: Default::default(),
    });
    let ops = vec![
        GoalOp::Eq,
        GoalOp::Ne,
        GoalOp::Lt,
        GoalOp::Le,
        GoalOp::Gt,
        GoalOp::Ge,
        GoalOp::In,
    ];
    (
        (ident(), ident(), vec(arg, 0..3)),
        (prop::sample::select(ops), goal_value(), goal_value()),
        doc(),
        trivia(),
    )
        .prop_map(|((name, metric, args), (op, a, b), doc, trivia)| {
            let (value, min, max) = if op == GoalOp::In {
                (None, Some(a), Some(b))
            } else {
                (Some(a), None, None)
            };
            Goal {
                name,
                metric: Metric {
                    name: metric,
                    args,
                    span: Default::default(),
                },
                op,
                value,
                min,
                max,
                doc,
                trivia,
                span: Default::default(),
            }
        })
        .boxed()
}

fn section_trivia(assume_allowed: bool) -> BoxedStrategy<Option<SectionTrivia>> {
    (trivia(), vec(comment(), 0..2))
        .prop_map(move |(mut trivia, end_comments)| {
            trivia.blank_line_before = false;
            if !assume_allowed {
                trivia.assume.clear();
            }
            (!trivia.is_empty() || !end_comments.is_empty()).then_some(SectionTrivia {
                trivia,
                end_comments,
            })
        })
        .boxed()
}

/// The sections that hold lists, in the order of section 5.1.
const LIST_SECTIONS: [&str; 10] = [
    "params",
    "components",
    "board",
    "zones",
    "setup",
    "actions",
    "triggers",
    "end",
    "invariants",
    "goals",
];

fn program() -> BoxedStrategy<Program> {
    let game = (
        ident(),
        "[a-zA-Z0-9 \"\\\\\nü]{0,20}",
        doc(),
        vec(assume(), 0..2),
        prop_trivia(false),
    )
        .prop_map(|(name, title, doc, assume, tt)| {
            let mut map = PropertyTriviaMap::new();
            put(&mut map, "title", tt);
            first_without_blank(&mut map, "title");
            GameSection {
                name,
                title,
                doc,
                assume,
                property_trivia: map,
                span: Default::default(),
            }
        });
    let players = (1u64..=12, 1u64..=1200, prop_trivia(false)).prop_map(|(min, max, tc)| {
        let mut map = PropertyTriviaMap::new();
        put(&mut map, "count", tc);
        first_without_blank(&mut map, "count");
        Players {
            min,
            max,
            property_trivia: map,
            span: Default::default(),
        }
    });
    let turn = (ident(), vec(step(), 1..3), prop_trivia(false)).prop_map(|(order, steps, to)| {
        let mut map = PropertyTriviaMap::new();
        put(&mut map, "order", to);
        first_without_blank(&mut map, "order");
        Turn {
            order,
            steps,
            property_trivia: map,
            span: Default::default(),
        }
    });
    let scoring = (
        option::of(stmts(0..3)),
        names(),
        prop_trivia(true),
        prop_trivia(false),
    )
        .prop_map(|(final_block, rank_by, tf, tr)| {
            let mut map = PropertyTriviaMap::new();
            if final_block.is_some() {
                put(&mut map, "final", tf);
            }
            put(&mut map, "rank_by", tr);
            first_without_blank(
                &mut map,
                if final_block.is_some() {
                    "final"
                } else {
                    "rank_by"
                },
            );
            Scoring {
                final_block,
                rank_by,
                property_trivia: map,
                span: Default::default(),
            }
        });
    let header = (
        vec(comment(), 0..2),
        option::of(comment()),
        vec(comment(), 0..2),
    );
    let sections_a = (
        option::of(game),
        items(param(), 0..3),
        option::of(players),
        items(component(), 0..4),
        items(board(), 0..2),
        items(zone(), 0..3),
        stmts(0..3),
    );
    let sections_b = (
        option::of(turn),
        items(action(), 0..3),
        items(trigger(), 0..2),
        items(condition(), 0..2),
        option::of(scoring),
        items(
            (ident(), expr(), doc(), trivia())
                .prop_map(|(name, expr, doc, trivia)| Invariant {
                    name,
                    expr,
                    doc,
                    trivia,
                    span: Default::default(),
                })
                .boxed(),
            0..2,
        ),
        items(goal(), 0..2),
    );
    let trivia_of_sections = (
        section_trivia(false),
        vec(section_trivia(true), LIST_SECTIONS.len()),
        vec(section_trivia(true), 3),
    );
    (header, sections_a, sections_b, trivia_of_sections)
        .prop_map(|(header, a, b, (tgame, tlists, tothers))| {
            let (header_comments, header_trailing_comment, end_comments) = header;
            let (game, params, players, components, board, zones, setup) = a;
            let (turn, actions, triggers, end, scoring, invariants, goals) = b;
            let mut section_trivia = std::collections::BTreeMap::new();
            if game.is_some()
                && let Some(t) = tgame
            {
                section_trivia.insert("game".to_owned(), t);
            }
            for (name, t) in LIST_SECTIONS.iter().zip(tlists) {
                if let Some(t) = t {
                    section_trivia.insert((*name).to_owned(), t);
                }
            }
            let present = [players.is_some(), turn.is_some(), scoring.is_some()];
            for ((name, t), present) in ["players", "turn", "scoring"]
                .iter()
                .zip(tothers)
                .zip(present)
            {
                if let (Some(t), true) = (t, present) {
                    section_trivia.insert((*name).to_owned(), t);
                }
            }
            Program {
                dsl: 0,
                header_comments,
                header_trailing_comment,
                section_trivia,
                game,
                params,
                players,
                components,
                board,
                zones,
                setup,
                turn,
                actions,
                triggers,
                end,
                scoring,
                invariants,
                goals,
                end_comments,
            }
        })
        .boxed()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    // US-103 D-5: for a generated AST, the text parses back to the same AST
    // up to the parentheses that precedence needed; formatting that AST
    // gives the same text (so format(format(x)) == format(x)), and the text
    // follows the layout rules of section 3.10.
    #[test]
    fn us103_generated_programs_round_trip(program in program()) {
        let text = format(&program);
        let back = match parse(&text) {
            Ok(p) => p,
            Err(d) => return Err(TestCaseError::fail(format!("{d}\n--- text ---\n{text}"))),
        };
        prop_assert_eq!(
            without_parens(&tester_common::to_json(&back)),
            without_parens(&tester_common::to_json(&program)),
            "\n--- text ---\n{}", text
        );
        prop_assert_eq!(format(&back), text.clone());
        prop_assert_eq!(parse(&format(&back)).ok(), Some(back));
        let problems = layout_problems(&text);
        prop_assert!(problems.is_empty(), "{:?}\n--- text ---\n{}", problems, text);
    }
}

// ---------------------------------------------------------------------------
// Mutations of real files.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Op {
    // Layout only: no AST changes.
    Reindent(usize, u8),
    Space(usize, usize),
    Tab(usize, usize),
    BreakAfterComma(usize, usize),
    Join(usize),
    Split(usize),
    BlankAfterOpen(usize),
    BlankBeforeClose(usize),
    DoubleBlank(usize),
    // Trivia: blank lines and comments anywhere.
    Blank(usize),
    TrailingComment(usize, u8),
    CommentLine(usize, u8),
}

fn layout_op() -> BoxedStrategy<Op> {
    let i = any::<usize>();
    prop_oneof![
        1 => (i, any::<u8>()).prop_map(|(i, n)| Op::Reindent(i, n)),
        1 => (i, any::<usize>()).prop_map(|(i, k)| Op::Space(i, k)),
        1 => (i, any::<usize>()).prop_map(|(i, k)| Op::Tab(i, k)),
        1 => (i, any::<usize>()).prop_map(|(i, k)| Op::BreakAfterComma(i, k)),
        2 => i.prop_map(Op::Join),
        2 => i.prop_map(Op::Split),
        1 => i.prop_map(Op::BlankAfterOpen),
        1 => i.prop_map(Op::BlankBeforeClose),
        1 => i.prop_map(Op::DoubleBlank),
    ]
    .boxed()
}

fn any_op() -> BoxedStrategy<Op> {
    let i = any::<usize>();
    prop_oneof![
        3 => layout_op(),
        1 => i.prop_map(Op::Blank),
        1 => (i, any::<u8>()).prop_map(|(i, n)| Op::TrailingComment(i, n)),
        1 => (i, any::<u8>()).prop_map(|(i, n)| Op::CommentLine(i, n)),
    ]
    .boxed()
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// A line with code only: no string, comment, doc comment or annotation, so
/// that changing its spaces changes no text the AST keeps.
fn plain(line: &str) -> bool {
    !line.contains('"') && !line.contains("//") && !line.trim_start().starts_with('@')
}

/// Byte offsets of `pat` in `line` after the indentation.
fn positions(line: &str, pat: &str) -> Vec<usize> {
    let start = indent_of(line).len();
    line[start..]
        .match_indices(pat)
        .map(|(i, _)| start + i)
        .collect()
}

fn apply(lines: &mut Vec<String>, op: &Op) {
    if lines.is_empty() {
        return;
    }
    let n = lines.len();
    match *op {
        Op::Reindent(i, k) => {
            let l = &mut lines[i % n];
            if !l.trim().is_empty() {
                let indent = if k % 5 == 0 {
                    "\t".to_owned()
                } else {
                    " ".repeat(usize::from(k % 7))
                };
                *l = format!("{indent}{}", l.trim_start());
            }
        }
        Op::Space(i, k) | Op::Tab(i, k) => {
            let l = &mut lines[i % n];
            let at = positions(l, " ");
            if plain(l) && !at.is_empty() {
                let p = at[k % at.len()];
                let with = if matches!(op, Op::Tab(..)) {
                    " \t"
                } else {
                    "  "
                };
                l.replace_range(p..p + 1, with);
            }
        }
        Op::BreakAfterComma(i, k) => {
            let i = i % n;
            let at = positions(&lines[i], ", ");
            if plain(&lines[i]) && !at.is_empty() {
                let p = at[k % at.len()];
                let l = lines[i].clone();
                let indent = indent_of(&l);
                lines[i] = l[..=p].to_owned();
                lines.insert(i + 1, format!("{indent}    {}", &l[p + 2..]));
            }
        }
        Op::Join(i) => {
            let i = i % n;
            if i + 2 < n {
                let (open, item, close) = (&lines[i], &lines[i + 1], &lines[i + 2]);
                let item_ok = plain(item)
                    || (item.contains('"')
                        && !item.contains("//")
                        && !item.trim_start().starts_with('@'));
                if open.ends_with('{')
                    && plain(open)
                    && item_ok
                    && !item.trim().is_empty()
                    && !item.trim_start().starts_with('}')
                    && !item.trim_end().ends_with('{')
                    && !item.trim_end().ends_with(',')
                    && !item.trim_end().ends_with('(')
                    && close.trim() == "}"
                {
                    let joined = format!("{} {} }}", open, item.trim());
                    lines.splice(i..i + 3, [joined]);
                }
            }
        }
        Op::Split(i) => {
            let i = i % n;
            let l = lines[i].clone();
            if plain(&l)
                && let (Some(open), true) = (l.find(" { "), l.ends_with(" }"))
            {
                let indent = indent_of(&l).to_owned();
                let head = &l[..=open];
                let inner = &l[open + 3..l.len() - 2];
                lines.splice(
                    i..=i,
                    [
                        format!("{}{{", head),
                        format!("{indent}  {inner}"),
                        format!("{indent}}}"),
                    ],
                );
            }
        }
        Op::BlankAfterOpen(i) => {
            let i = i % n;
            if lines[i].ends_with('{') && plain(&lines[i]) {
                lines.insert(i + 1, String::new());
            }
        }
        Op::BlankBeforeClose(i) => {
            let i = i % n;
            if lines[i].trim_start().starts_with('}') {
                lines.insert(i, String::new());
            }
        }
        Op::DoubleBlank(i) => {
            let i = i % n;
            if lines[i].is_empty() {
                lines.insert(i, String::new());
            }
        }
        Op::Blank(i) => lines.insert(i % n, String::new()),
        Op::TrailingComment(i, k) => {
            let l = &mut lines[i % n];
            if !l.contains("//") && !l.trim_start().starts_with('@') && !l.trim().is_empty() {
                l.push_str(&format!("  // m{k}"));
            }
        }
        Op::CommentLine(i, k) => {
            let i = i % n;
            let indent = indent_of(&lines[i]).to_owned();
            lines.insert(i, format!("{indent}// line {k}"));
        }
    }
}

fn mutate(seed: &str, ops: &[Op]) -> String {
    let mut lines: Vec<String> = seed.lines().map(str::to_owned).collect();
    for op in ops {
        apply(&mut lines, op);
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// Canonical seeds: Nim, War and the parser fixture with comments in many
/// places, formatted.
fn canonical_seeds() -> Vec<String> {
    vec![
        tester_common::nim().to_owned(),
        tester_common::war().to_owned(),
        format_source(tester_common::EVERYTHING).unwrap(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    // US-103 D-5: changes of layout only (indentation, spaces, tabs, line
    // breaks after commas, one-line blocks joined or split, blank lines
    // after `{`, before `}` and doubled) leave the AST unchanged, so a
    // canonical file comes back byte for byte (section 3.10).
    #[test]
    fn us103_layout_mutations_give_the_canonical_file_back(
        seed in 0usize..3,
        ops in vec(layout_op(), 1..12),
    ) {
        let seeds = canonical_seeds();
        let canonical = &seeds[seed];
        let mutated = mutate(canonical, &ops);
        let program = match parse(&mutated) {
            Ok(p) => p,
            Err(d) => return Err(TestCaseError::fail(format!("{d}\n--- mutated ---\n{mutated}"))),
        };
        prop_assert!(program == parse(canonical).unwrap(), "AST changed:\n{}", mutated);
        prop_assert_eq!(format(&program), canonical.clone(), "\n--- mutated ---\n{}", mutated);
    }

    // US-103 D-5: blank lines and comments anywhere, together with layout
    // changes: `parse(format(x)) == parse(x)` and
    // `format(format(x)) == format(x)` for every mutant that parses.
    #[test]
    fn us103_trivia_mutations_round_trip(
        seed in 0usize..5,
        ops in vec(any_op(), 1..16),
    ) {
        let seeds = [
            tester_common::nim(),
            tester_common::war(),
            tester_common::EVERYTHING,
            tester_common::SMALL,
            format_source(tester_common::EVERYTHING).unwrap().as_str(),
        ]
        .map(str::to_owned);
        let mutated = mutate(&seeds[seed], &ops);
        // Blank or comment lines between a doc comment or `@assume` and
        // its item are errors (E1031, E1029): nothing to format.
        let Ok(program) = parse(&mutated) else { return Ok(()) };
        let text = format(&program);
        let back = match parse(&text) {
            Ok(p) => p,
            Err(d) => return Err(TestCaseError::fail(format!("{d}\n--- text ---\n{text}"))),
        };
        prop_assert!(back == program, "\n--- mutated ---\n{}\n--- text ---\n{}", mutated, text);
        prop_assert_eq!(format(&back), text.clone());
        let problems = layout_problems(&text);
        prop_assert!(problems.is_empty(), "{:?}\n--- text ---\n{}", problems, text);
    }
}

fn count_parens(v: &Value) -> usize {
    match v {
        Value::Object(map) => {
            usize::from(map.get("node") == Some(&Value::from("paren")))
                + map.values().map(count_parens).sum::<usize>()
        }
        Value::Array(items) => items.iter().map(count_parens).sum(),
        _ => 0,
    }
}

/// Features of a formatted program that section 3.10 lays out differently.
type Feature = (&'static str, fn(&str, bool) -> bool);

const FEATURES: [Feature; 11] = [
    ("broken parameter list", |t, _| t.contains("(\n")),
    ("broken name list", |t, _| {
        t.lines()
            .zip(t.lines().skip(1))
            .any(|(a, b)| a.ends_with(" {") && b.ends_with(',') && !b.trim().contains(' '))
    }),
    ("broken choose", |t, _| {
        t.lines()
            .any(|l| l.trim_start().starts_with("choose: ") && l.ends_with(','))
    }),
    ("one-line block", |t, _| {
        t.lines()
            .any(|l| l.contains(" { ") && l.ends_with(" }") && !l.contains("//"))
    }),
    ("line over 100 columns", |t, _| {
        t.lines().any(|l| l.chars().count() > 100)
    }),
    ("added parentheses", |_, added| added),
    ("trailing comment", |t, _| {
        t.lines()
            .any(|l| !l.trim_start().starts_with("//") && l.contains("  //"))
    }),
    ("doc comment", |t, _| t.contains("///")),
    ("annotation", |t, _| t.contains("@assume A")),
    ("blank line inside a block", |t, _| t.contains("\n\n  ")),
    ("else if", |t, _| t.contains("} else if ")),
];

// US-103 D-5: the generated programs reach the layouts that section 3.10
// tells apart, so the round-trip property is not met by easy cases only:
// broken lists of each style, one-line blocks, long lines, parentheses the
// formatter adds, every kind of trivia.
#[test]
fn us103_generated_programs_cover_the_layout_rules() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let strategy = program();
    let mut seen = [0usize; FEATURES.len()];
    for _ in 0..300 {
        let program = strategy.new_tree(&mut runner).unwrap().current();
        let text = format(&program);
        let back = parse(&text).unwrap();
        let added = count_parens(&tester_common::to_json(&back))
            > count_parens(&tester_common::to_json(&program));
        for (n, (_, has)) in seen.iter_mut().zip(FEATURES) {
            if has(&text, added) {
                *n += 1;
            }
        }
    }
    let rare: Vec<(&str, usize)> = FEATURES
        .iter()
        .zip(seen)
        .filter(|(_, n)| *n < 5)
        .map(|((name, _), n)| (*name, n))
        .collect();
    assert!(
        rare.is_empty(),
        "rarely generated: {rare:?} (all: {seen:?})"
    );
}
