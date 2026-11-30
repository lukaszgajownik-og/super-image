//! The canonical AST of section 13 of the spec.
//!
//! Serialising a [`Program`] with serde gives the JSON of section 13; the
//! JSON Schema is [`crate::AST_SCHEMA`]. Field names are part of the spec:
//! changing one is a change of `docs/dsl-spec.md` (section 19).
//!
//! The AST is syntactic: names are not resolved, so `heap(which)` is a
//! [`Expr::Call`] whether `heap` is a zone, a counter or a function.
//!
//! Trivia (comments, `@assume`, blank lines) are part of the AST and of its
//! equality, so that the formatter can reproduce a canonical file byte for
//! byte (section 13.1). Spans are not part of equality (see [`NodeSpan`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::span::{NodeSpan, Span};

/// `@assume` above an item (section 3.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assume {
    /// `A1`, `A2`, ...
    pub id: String,
    /// The text, unescaped.
    pub text: String,
    /// The whole `@assume` line.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// The trivia of an item (section 13.1). In JSON its fields sit directly in
/// the node or the trivia map entry that holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trivia {
    /// The `@assume` lines above the item.
    #[serde(default)]
    pub assume: Vec<Assume>,
    /// `//` comments on the lines above the item, each the text after `//`,
    /// then comments that have no position of their own inside the item.
    #[serde(default)]
    pub comments: Vec<String>,
    /// The text after `//` of a comment at the end of the item's line.
    #[serde(default)]
    pub trailing_comment: Option<String>,
    /// One or more blank lines separate the item from the one before it.
    #[serde(default)]
    pub blank_line_before: bool,
}

impl Trivia {
    /// `true` when every field is empty, `null` or `false`.
    pub fn is_empty(&self) -> bool {
        self.assume.is_empty()
            && self.comments.is_empty()
            && self.trailing_comment.is_none()
            && !self.blank_line_before
    }
}

/// Trivia of a property or a sub-block, in a `property_trivia` map.
/// `end_comments` exists only for the blocks `require`, `cost`, `effect`
/// and `final`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertyTrivia {
    /// The common trivia fields.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments after the last item of the sub-block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_comments: Option<Vec<String>>,
}

/// `property_trivia`: property key or block keyword to its trivia. Holds only
/// entries whose trivia are not all empty.
pub type PropertyTriviaMap = BTreeMap<String, PropertyTrivia>;

/// Trivia around a section header, in the root map `section_trivia`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionTrivia {
    /// The common trivia fields.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}` of the section.
    #[serde(default)]
    pub end_comments: Vec<String>,
}

/// The root of a parsed file (section 13.2). Absent optional sections are
/// `[]`, or `null` for `game`, `players`, `turn` and `scoring`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    /// The language version of the header, always 0 in v0.
    pub dsl: u64,
    /// `//` comments above `dsl 0`.
    pub header_comments: Vec<String>,
    /// A comment after `dsl 0` on the same line.
    pub header_trailing_comment: Option<String>,
    /// Section keyword to the trivia of its header.
    pub section_trivia: BTreeMap<String, SectionTrivia>,
    /// `game`.
    pub game: Option<GameSection>,
    /// `params`.
    pub params: Vec<Param>,
    /// `players`.
    pub players: Option<Players>,
    /// `components`.
    pub components: Vec<Component>,
    /// `board`.
    pub board: Vec<Board>,
    /// `zones`.
    pub zones: Vec<Zone>,
    /// `setup`.
    pub setup: Vec<Stmt>,
    /// `turn`.
    pub turn: Option<Turn>,
    /// `actions`.
    pub actions: Vec<Action>,
    /// `triggers`.
    pub triggers: Vec<Trigger>,
    /// `end`.
    pub end: Vec<Condition>,
    /// `scoring`.
    pub scoring: Option<Scoring>,
    /// `invariants`.
    pub invariants: Vec<Invariant>,
    /// `goals`.
    pub goals: Vec<Goal>,
    /// Comments after the last section.
    pub end_comments: Vec<String>,
}

/// `game name { title: "..." }`. Its other trivia are in `section_trivia`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSection {
    /// The game's identifier.
    pub name: String,
    /// The human label.
    pub title: String,
    /// The one-paragraph description.
    pub doc: Option<String>,
    /// `@assume` lines above `game`.
    pub assume: Vec<Assume>,
    /// Trivia of `title:`.
    pub property_trivia: PropertyTriviaMap,
    /// From `game` to the closing `}`.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `players { count: A to B }`; `count: N` gives `min == max == N`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Players {
    /// Fewest players.
    pub min: u64,
    /// Most players.
    pub max: u64,
    /// Trivia of `count:`.
    pub property_trivia: PropertyTriviaMap,
    /// From `players` to the closing `}`.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `param name: type = default`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "param")]
pub struct Param {
    /// The param's name.
    pub name: String,
    /// `int A to B` with literal bounds, or `bool`.
    #[serde(rename = "type")]
    pub ty: Type,
    /// A literal: `int` (possibly under unary `-`) or `bool`.
    pub default: Expr,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// The declaration line.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// A type: `int A to B`, `bool` or a named type (`player`, an enum, a node,
/// edge or cell type).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum Type {
    /// `int min to max`.
    IntType {
        /// Lower bound.
        min: Box<Expr>,
        /// Upper bound.
        max: Box<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `bool`.
    BoolType {
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// A name.
    NamedType {
        /// The type's name.
        name: String,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
}

/// A card field or an action parameter: `name: type`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    /// Field or parameter name.
    pub name: String,
    /// Its type.
    #[serde(rename = "type")]
    pub ty: Type,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// A declaration in `components`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum Component {
    /// `enum name { a, b }`.
    Enum(EnumDecl),
    /// `token name { ... }`.
    Token(TokenDecl),
    /// `card name(fields) { ... }`.
    Card(CardDecl),
    /// `counter name per K: int A to B = D`.
    Counter(CounterDecl),
}

/// `enum name { a, b }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumDecl {
    /// The enum's name.
    pub name: String,
    /// Its values in declaration order.
    pub values: Vec<String>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia; comments between the values are appended to `comments`.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `token name { copies: e  start: z }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenDecl {
    /// The kind's name.
    pub name: String,
    /// `copies:`, or `null` for the default 1.
    pub copies: Option<Expr>,
    /// `start:`.
    pub start: ZoneRef,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `copies:` and `start:`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `card name(field: type, ...) { copies: e  start: z }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDecl {
    /// The kind's name.
    pub name: String,
    /// The fields, at least one.
    pub fields: Vec<Field>,
    /// `copies:`, or `null` for the default 1.
    pub copies: Option<Expr>,
    /// `start:`.
    pub start: ZoneRef,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `copies:` and `start:`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `counter name per K: int min to max = default`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterDecl {
    /// The counter's name.
    pub name: String,
    /// The `per` key, or `null`.
    pub per: Option<String>,
    /// Lower bound.
    pub min: Expr,
    /// Upper bound.
    pub max: Expr,
    /// Initial value.
    pub default: Expr,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// A declaration in `board`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum Board {
    /// `graph name { node ... edge ... }`.
    Graph(GraphDecl),
    /// `grid name { cell c  width: w  height: h }`.
    Grid(GridDecl),
}

/// `graph name { ... }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphDecl {
    /// The graph's name.
    pub name: String,
    /// `node` declarations.
    pub nodes: Vec<NodeType>,
    /// `edge` declarations.
    pub edges: Vec<EdgeType>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `node name { a, b }` inside a graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "node_type")]
pub struct NodeType {
    /// The node type's name.
    pub name: String,
    /// Its nodes in declaration order.
    pub values: Vec<String>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia; comments between the values are appended to `comments`.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `edge name { e: a, b ... }` inside a graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "edge_type")]
pub struct EdgeType {
    /// The edge type's name.
    pub name: String,
    /// Its edges in declaration order.
    pub edges: Vec<Edge>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// One edge `name: a, b`. A declaration (section 4.2), so it carries a doc
/// comment and trivia.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "edge")]
pub struct Edge {
    /// The edge's name.
    pub name: String,
    /// First end node, as written.
    pub a: String,
    /// Second end node, as written.
    pub b: String,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `grid name { cell c  width: w  height: h }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridDecl {
    /// The grid's name.
    pub name: String,
    /// The cell type's name.
    pub cell: String,
    /// Columns.
    pub width: Expr,
    /// Rows.
    pub height: Expr,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `cell`, `width:` and `height:`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `zone name per K { visibility: v  ordered: b }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "zone")]
pub struct Zone {
    /// The zone's name.
    pub name: String,
    /// The `per` key, or `null`.
    pub per: Option<String>,
    /// `public`, `owner` or `hidden` (checked by the validator).
    pub visibility: String,
    /// `ordered:`, `false` when absent.
    pub ordered: bool,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `visibility:` and `ordered:`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `turn { order: o  step ... }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    /// `order:`, `seats` in v0.
    pub order: String,
    /// The steps in declaration order.
    pub steps: Vec<Step>,
    /// Trivia of `order:`.
    pub property_trivia: PropertyTriviaMap,
    /// From `turn` to the closing `}`.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `step name { choose: a, b }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "step")]
pub struct Step {
    /// The step's name.
    pub name: String,
    /// Action names, in order.
    pub choose: Vec<String>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `choose:`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `action name(params) { require { } cost { } effect { } }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "action")]
pub struct Action {
    /// The action's name.
    pub name: String,
    /// Parameters, `[]` without parentheses.
    pub params: Vec<Field>,
    /// `require` conditions, `[]` without a `require` block.
    pub require: Vec<Require>,
    /// `cost` statements, or `null`.
    pub cost: Option<Vec<Stmt>>,
    /// `effect` statements, or `null`.
    pub effect: Option<Vec<Stmt>>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `require`, `cost` and `effect`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// One condition line of `require`: an expression node with trivia fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Require {
    /// The condition.
    #[serde(flatten)]
    pub expr: Expr,
    /// Its trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
}

/// `trigger name per K { on: emptied(z)  when: e  effect { } }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "trigger")]
pub struct Trigger {
    /// The trigger's name.
    pub name: String,
    /// The `per` key, or `null`.
    pub per: Option<String>,
    /// `on:`.
    pub on: Event,
    /// `when:`, or `null`.
    pub when: Option<Expr>,
    /// `effect` statements.
    pub effect: Vec<Stmt>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `on:`, `when:` and `effect`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `emptied(z)`: the event name (checked by the validator) and its zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// `emptied` in v0.
    pub event: String,
    /// The zone instance.
    pub zone: ZoneRef,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `condition name per K { when: e  outcome: o }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "condition")]
pub struct Condition {
    /// The condition's name.
    pub name: String,
    /// The `per` key, or `null`.
    pub per: Option<String>,
    /// `when:`.
    pub when: Expr,
    /// `outcome:`.
    pub outcome: Outcome,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Trivia of `when:` and `outcome:`.
    pub property_trivia: PropertyTriviaMap,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `win(p)`, `lose(p)`, `draw` or `by_score`. The parser takes any name; the
/// validator checks it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// The outcome's name.
    pub kind: String,
    /// The argument in parentheses, or `null`.
    pub player: Option<Expr>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `scoring { final { } rank_by: a, b }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scoring {
    /// `final` statements, or `null`.
    #[serde(rename = "final")]
    pub final_block: Option<Vec<Stmt>>,
    /// Counter names.
    pub rank_by: Vec<String>,
    /// Trivia of `final` and `rank_by:`.
    pub property_trivia: PropertyTriviaMap,
    /// From `scoring` to the closing `}`.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `invariant name: e`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "invariant")]
pub struct Invariant {
    /// The invariant's name.
    pub name: String,
    /// The condition.
    pub expr: Expr,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `goal name: metric op value` or `goal name: metric in min to max`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename = "goal")]
pub struct Goal {
    /// The goal's name.
    pub name: String,
    /// The metric.
    pub metric: Metric,
    /// The comparison.
    pub op: GoalOp,
    /// The value of a comparison, `null` with `in`.
    pub value: Option<GoalValue>,
    /// The lower bound with `in`, `null` otherwise.
    pub min: Option<GoalValue>,
    /// The upper bound with `in`, `null` otherwise.
    pub max: Option<GoalValue>,
    /// Doc comment.
    pub doc: Option<String>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `win_rate(seat: 1)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metric {
    /// The metric's name (not checked in v0, section 7.14).
    pub name: String,
    /// Arguments, `[]` without parentheses.
    pub args: Vec<MetricArg>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `seat: 1`, `seat: name`, `name` or `5%`. A bare name is
/// `{"name": null, "value": "<name>"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricArg {
    /// The argument's name before `:`, or `null`.
    pub name: Option<String>,
    /// A goal value or a name.
    pub value: Option<MetricValue>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// A metric argument value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetricValue {
    /// A name.
    Name(String),
    /// A number, a percentage or percentage points.
    Value(GoalValue),
}

/// `-5`, `55%`, `3pp`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalValue {
    /// The integer, with its sign.
    pub value: i64,
    /// `null`, `percent` or `pp`.
    pub unit: Option<GoalUnit>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// The unit of a goal value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalUnit {
    /// `55%`.
    Percent,
    /// `3pp`.
    Pp,
}

/// The operator of a goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalOp {
    /// `==`
    #[serde(rename = "==")]
    Eq,
    /// `!=`
    #[serde(rename = "!=")]
    Ne,
    /// `<`
    #[serde(rename = "<")]
    Lt,
    /// `<=`
    #[serde(rename = "<=")]
    Le,
    /// `>`
    #[serde(rename = ">")]
    Gt,
    /// `>=`
    #[serde(rename = ">=")]
    Ge,
    /// `in min to max`
    #[serde(rename = "in")]
    In,
}

/// A zone instance: `z` or `z(key)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneRef {
    /// The zone's name.
    pub zone: String,
    /// The key, or `null`.
    pub key: Option<Expr>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// A statement (section 9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum Stmt {
    /// `move N from A to (bottom of) B`.
    Move(Move),
    /// `deal N from A to z`.
    Deal(Deal),
    /// `shuffle z`.
    Shuffle(Shuffle),
    /// `let x = e`.
    Let(Let),
    /// `let x = roll A to B`.
    LetRoll(LetRoll),
    /// `c = e`, `c += e`, `c -= e`.
    Assign(Assign),
    /// `if c { } else if c { } else { }`.
    If(If),
    /// `for x in s { }`.
    For(For),
}

/// The amount of `move` and `deal`: `all` or an expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Amount {
    /// `all`, written `"all"` in JSON.
    All,
    /// A number.
    Expr(Expr),
}

impl Serialize for Amount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Amount::All => serializer.serialize_str("all"),
            Amount::Expr(e) => e.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Amount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Word(String),
            Expr(Expr),
        }
        match Repr::deserialize(deserializer)? {
            Repr::Word(w) if w == "all" => Ok(Amount::All),
            Repr::Word(w) => Err(serde::de::Error::custom(format!(
                "expected \"all\" or an expression, found \"{w}\""
            ))),
            Repr::Expr(e) => Ok(Amount::Expr(e)),
        }
    }
}

/// `move amount from from to (bottom of) to`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    /// `all` or a number.
    pub amount: Amount,
    /// Source zone instance.
    pub from: ZoneRef,
    /// Target zone instance.
    pub to: ZoneRef,
    /// `to bottom of`.
    pub bottom: bool,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `deal amount from from to z`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deal {
    /// `all` or a number per player.
    pub amount: Amount,
    /// Source zone instance.
    pub from: ZoneRef,
    /// Name of the `per player` target zone.
    pub to: String,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `shuffle z`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shuffle {
    /// The zone instance.
    pub zone: ZoneRef,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `let name = value`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Let {
    /// The local's name.
    pub name: String,
    /// Its value.
    pub value: Expr,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `let name = roll min to max`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LetRoll {
    /// The local's name.
    pub name: String,
    /// Lowest roll.
    pub min: Expr,
    /// Highest roll.
    pub max: Expr,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `target op value`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assign {
    /// The counter instance.
    pub target: Target,
    /// `=`, `+=` or `-=`.
    pub op: AssignOp,
    /// The right side.
    pub value: Expr,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// The target of an assignment: `c` or `c(key)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// The counter's name.
    pub name: String,
    /// The key, or `null`.
    pub key: Option<Expr>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// The operator of an assignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssignOp {
    /// `=`
    #[serde(rename = "=")]
    Set,
    /// `+=`
    #[serde(rename = "+=")]
    Add,
    /// `-=`
    #[serde(rename = "-=")]
    Sub,
}

/// `if cond { } else if cond { } else { }`.
///
/// Each branch, the first one included, and the `else` carry the
/// `end_comments` of their own block; the trailing comment after the first
/// `{` is the statement's `trailing_comment`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct If {
    /// `if` and `else if` branches in order.
    pub branches: Vec<IfBranch>,
    /// The `else` block, or `null`.
    #[serde(rename = "else")]
    pub else_branch: Option<ElseBranch>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `if cond { body }` or `else if cond { body }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IfBranch {
    /// The condition.
    pub cond: Expr,
    /// The statements.
    pub body: Vec<Stmt>,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `else { body }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElseBranch {
    /// The statements.
    pub body: Vec<Stmt>,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// `for var in over { body }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct For {
    /// The loop variable.
    pub var: String,
    /// The set.
    pub over: Expr,
    /// The statements.
    pub body: Vec<Stmt>,
    /// Trivia.
    #[serde(flatten)]
    pub trivia: Trivia,
    /// Comments before the closing `}`.
    pub end_comments: Vec<String>,
    /// Location.
    #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
    pub span: NodeSpan,
}

/// An expression (section 8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum Expr {
    /// An integer literal.
    Int {
        /// Its value, 0 to 2^53 - 1.
        value: i64,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `true` or `false`.
    Bool {
        /// Its value.
        value: bool,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// A name, `players`, `actor` and `turns` included.
    Name {
        /// The name.
        name: String,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `callee(args)`.
    Call {
        /// The function, zone or counter name (`all` included).
        callee: String,
        /// The arguments.
        args: Vec<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `callee(body for var in over)`.
    Comprehension {
        /// `all`, `any` or `sum` (checked by the validator).
        callee: String,
        /// The expression evaluated per element.
        body: Box<Expr>,
        /// The variable.
        var: String,
        /// The set.
        over: Box<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `object.attr`.
    Attr {
        /// The value whose attribute is read.
        object: Box<Expr>,
        /// The attribute.
        attr: String,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `-x` or `not x`.
    Unary {
        /// The operator.
        op: UnaryOp,
        /// The operand.
        operand: Box<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `left op right`.
    Binary {
        /// The operator.
        op: BinaryOp,
        /// Left operand.
        left: Box<Expr>,
        /// Right operand.
        right: Box<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `value in min to max`.
    InRange {
        /// The tested value.
        value: Box<Expr>,
        /// Lower bound.
        min: Box<Expr>,
        /// Upper bound.
        max: Box<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `min to max` as a set.
    Range {
        /// First element.
        min: Box<Expr>,
        /// Last element.
        max: Box<Expr>,
        /// Location.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
    /// `(expr)`, kept so that the formatter reproduces the parentheses.
    Paren {
        /// The expression inside.
        expr: Box<Expr>,
        /// Location, parentheses included.
        #[serde(default, skip_serializing_if = "NodeSpan::is_unknown")]
        span: NodeSpan,
    },
}

impl Expr {
    /// The location of the expression.
    pub fn span(&self) -> Span {
        match self {
            Expr::Int { span, .. }
            | Expr::Bool { span, .. }
            | Expr::Name { span, .. }
            | Expr::Call { span, .. }
            | Expr::Comprehension { span, .. }
            | Expr::Attr { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::InRange { span, .. }
            | Expr::Range { span, .. }
            | Expr::Paren { span, .. } => span.get(),
        }
    }
}

/// Unary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnaryOp {
    /// `-`
    #[serde(rename = "-")]
    Neg,
    /// `not`
    #[serde(rename = "not")]
    Not,
}

/// Binary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinaryOp {
    /// `or`
    #[serde(rename = "or")]
    Or,
    /// `and`
    #[serde(rename = "and")]
    And,
    /// `==`
    #[serde(rename = "==")]
    Eq,
    /// `!=`
    #[serde(rename = "!=")]
    Ne,
    /// `<`
    #[serde(rename = "<")]
    Lt,
    /// `<=`
    #[serde(rename = "<=")]
    Le,
    /// `>`
    #[serde(rename = ">")]
    Gt,
    /// `>=`
    #[serde(rename = ">=")]
    Ge,
    /// `+`
    #[serde(rename = "+")]
    Add,
    /// `-`
    #[serde(rename = "-")]
    Sub,
    /// `*`
    #[serde(rename = "*")]
    Mul,
    /// `/`
    #[serde(rename = "/")]
    Div,
    /// `mod`
    #[serde(rename = "mod")]
    Mod,
}

impl BinaryOp {
    /// The operator as written.
    pub const fn as_str(self) -> &'static str {
        match self {
            BinaryOp::Or => "or",
            BinaryOp::And => "and",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "mod",
        }
    }
}
