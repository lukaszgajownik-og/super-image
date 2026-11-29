//! Recursive-descent parser: the grammar of section 4 of the spec, the
//! restrictions the grammar does not express (sections 3, 4.4, 5.1, 5.2) and
//! the trivia of section 13.1.
//!
//! The parser stops at the first error. It is written by hand rather than
//! with a parser library so that every typical mistake gets its own code,
//! location and help (D-7), and so that comments and blank lines can be kept
//! exactly where section 13.1 puts them.

use std::collections::BTreeMap;

use crate::ast::{
    Action, Amount, Assign, AssignOp, Assume, BinaryOp, Board, CardDecl, Component, Condition,
    CounterDecl, Deal, Edge, EdgeType, ElseBranch, EnumDecl, Event, Expr, Field, For, GameSection,
    Goal, GoalOp, GoalUnit, GoalValue, GraphDecl, GridDecl, If, IfBranch, Invariant, Let, LetRoll,
    Metric, MetricArg, MetricValue, Move, NodeType, Outcome, Param, Players, Program,
    PropertyTrivia, PropertyTriviaMap, Require, Scoring, SectionTrivia, Shuffle, Step, Stmt,
    Target, TokenDecl, Trigger, Trivia, Turn, Type, UnaryOp, Zone, ZoneRef,
};
use crate::diagnostic::{Code, Diagnostic};
use crate::lexer::{Kind, Punct, Token};
use crate::span::Span;

type PResult<T> = Result<T, Diagnostic>;

/// The items of a property block: key, value and trivia.
type Props = Vec<(&'static str, Prop, Ctx)>;

/// Sections in their required order (section 5.1).
const SECTIONS: [&str; 14] = [
    "game",
    "params",
    "players",
    "components",
    "board",
    "zones",
    "setup",
    "turn",
    "actions",
    "triggers",
    "end",
    "scoring",
    "invariants",
    "goals",
];

/// Parses the tokens of a whole file.
pub(crate) fn parse_tokens(tokens: Vec<Token>) -> PResult<Program> {
    let eof = tokens
        .last()
        .cloned()
        .filter(|t| matches!(t.kind, Kind::Eof))
        .unwrap_or(Token {
            kind: Kind::Eof,
            span: Span::point(1, 1),
            text: String::new(),
            inner: Vec::new(),
        });
    let mut parser = Parser {
        toks: tokens,
        pos: 0,
        eof,
        frames: Vec::new(),
        last: Span::point(1, 1),
        depth: 0,
    };
    parser.program()
}

// ---------------------------------------------------------------------------
// Block rules of section 5.2.
// ---------------------------------------------------------------------------

/// Items a block takes, in their required order, the required ones and the
/// ones that may repeat.
struct Rules {
    owner: &'static str,
    order: &'static [&'static str],
    required: &'static [&'static str],
    repeat: &'static [&'static str],
}

const GAME: Rules = Rules {
    owner: "game",
    order: &["title"],
    required: &["title"],
    repeat: &[],
};
const PLAYERS: Rules = Rules {
    owner: "players",
    order: &["count"],
    required: &["count"],
    repeat: &[],
};
const TOKEN: Rules = Rules {
    owner: "token",
    order: &["copies", "start"],
    required: &["start"],
    repeat: &[],
};
const CARD: Rules = Rules {
    owner: "card",
    order: &["copies", "start"],
    required: &["start"],
    repeat: &[],
};
const GRAPH: Rules = Rules {
    owner: "graph",
    order: &["node", "edge"],
    required: &["node"],
    repeat: &["node", "edge"],
};
const GRID: Rules = Rules {
    owner: "grid",
    order: &["cell", "width", "height"],
    required: &["cell", "width", "height"],
    repeat: &[],
};
const ZONE: Rules = Rules {
    owner: "zone",
    order: &["visibility", "ordered"],
    required: &["visibility"],
    repeat: &[],
};
const TURN: Rules = Rules {
    owner: "turn",
    order: &["order", "step"],
    required: &["order", "step"],
    repeat: &["step"],
};
const STEP: Rules = Rules {
    owner: "step",
    order: &["choose"],
    required: &["choose"],
    repeat: &[],
};
const ACTION: Rules = Rules {
    owner: "action",
    order: &["require", "cost", "effect"],
    required: &[],
    repeat: &[],
};
const TRIGGER: Rules = Rules {
    owner: "trigger",
    order: &["on", "when", "effect"],
    required: &["on", "effect"],
    repeat: &[],
};
const CONDITION: Rules = Rules {
    owner: "condition",
    order: &["when", "outcome"],
    required: &["when", "outcome"],
    repeat: &[],
};
const SCORING: Rules = Rules {
    owner: "scoring",
    order: &["final", "rank_by"],
    required: &["rank_by"],
    repeat: &[],
};

/// The help of `E1027` for a missing key.
fn missing_help(key: &str) -> &'static str {
    match key {
        "title" => "add `title: \"<name of the game>\"`",
        "count" => "add `count: 2` or `count: 2 to 4`",
        "start" => "add `start: <zone>`",
        "node" => "add a `node <type> { <names> }` declaration",
        "cell" => "add `cell <cell type>`",
        "width" => "add `width: <columns>`",
        "height" => "add `height: <rows>`",
        "visibility" => "add `visibility: public`, `owner` or `hidden`",
        "order" => "add `order: seats`",
        "step" => "add a `step <name> { choose: <action> }`",
        "choose" => "add `choose: <action>`",
        "on" => "add `on: emptied(<zone>)`",
        "effect" => "add an `effect` block",
        "when" => "add `when: <condition>`",
        "outcome" => "add `outcome: win(<player>)`, `lose(<player>)`, `draw` or `by_score`",
        "rank_by" => "add `rank_by: <counter>`",
        _ => "add the missing item",
    }
}

/// Tracks the keys of one block: `E1025`, `E1028` and `E1027`.
struct KeyCheck {
    rules: &'static Rules,
    seen: Vec<&'static str>,
}

impl KeyCheck {
    fn new(rules: &'static Rules) -> Self {
        Self {
            rules,
            seen: Vec::new(),
        }
    }

    fn index(&self, key: &str) -> usize {
        self.rules
            .order
            .iter()
            .position(|k| *k == key)
            .unwrap_or(usize::MAX)
    }

    fn see(&mut self, key: &'static str, span: Span) -> PResult<()> {
        if self.seen.contains(&key) && !self.rules.repeat.contains(&key) {
            return Err(
                Diagnostic::new(Code::E1025, span, format!("duplicate property `{key}`"))
                    .help(format!("remove one of the two `{key}` lines")),
            );
        }
        let mine = self.index(key);
        if let Some(later) = self.seen.iter().find(|k| self.index(k) > mine) {
            return Err(Diagnostic::new(
                Code::E1028,
                span,
                format!("`{key}` is out of order in `{}`", self.rules.owner),
            )
            .help(format!(
                "move `{key}` above `{later}`; the order is {}",
                self.rules.order.join(", ")
            )));
        }
        self.seen.push(key);
        Ok(())
    }

    fn finish(&self, header: Span) -> PResult<()> {
        if let Some(key) = self.rules.required.iter().find(|k| !self.seen.contains(k)) {
            let what = if matches!(*key, "node" | "step") {
                format!("missing required `{key}` in `{}`", self.rules.owner)
            } else {
                format!(
                    "missing required property `{key}` in `{}`",
                    self.rules.owner
                )
            };
            return Err(Diagnostic::new(Code::E1027, header, what).help(missing_help(key)));
        }
        Ok(())
    }
}

/// Levenshtein distance, for "did you mean" helps.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = Vec::with_capacity(b.len().saturating_add(1));
        cur.push(i.saturating_add(1));
        for (j, cb) in b.iter().enumerate() {
            let sub = prev
                .get(j)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(usize::from(ca != *cb));
            let del = prev
                .get(j.saturating_add(1))
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let ins = cur.last().copied().unwrap_or(usize::MAX).saturating_add(1);
            cur.push(sub.min(del).min(ins));
        }
        prev = cur;
    }
    prev.last().copied().unwrap_or(0)
}

/// The closest of `options`, if it is close enough to be a likely typo.
fn closest<'a>(word: &str, options: &[&'a str]) -> Option<&'a str> {
    let limit = (word.chars().count() / 3).max(1);
    options
        .iter()
        .map(|o| (distance(word, o), *o))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, o)| o)
}

// ---------------------------------------------------------------------------
// Trivia while parsing.
// ---------------------------------------------------------------------------

/// Doc comment, trivia and block information of the item being parsed.
#[derive(Default)]
struct Ctx {
    doc: Option<String>,
    doc_span: Option<Span>,
    trivia: Trivia,
    /// `end_comments` of the block the item opened.
    end_comments: Option<Vec<String>>,
    /// The item opened a multi-line block, so a comment after its last `}`
    /// is not on the item's first line.
    multiline: bool,
}

impl Ctx {
    /// Takes the trailing comment and `end_comments` of the block the item
    /// opened.
    fn absorb(&mut self, info: &BlockInfo) {
        self.multiline = info.multiline;
        if info.multiline {
            self.trivia.trailing_comment.clone_from(&info.open_comment);
        }
        self.end_comments = Some(info.end_comments.clone());
    }

    /// A further block of the same item (`else if`, `else`): its trailing
    /// comment has no place of its own and goes to `comments`.
    fn absorb_more(&mut self, info: &BlockInfo) {
        self.multiline |= info.multiline;
        if let Some(c) = &info.open_comment {
            self.trivia.comments.push(c.clone());
        }
    }

    /// The entry for `property_trivia`, or `None` when all empty.
    fn property_trivia(self) -> Option<PropertyTrivia> {
        let empty_end = self.end_comments.as_ref().is_none_or(Vec::is_empty);
        if self.trivia.is_empty() && empty_end {
            return None;
        }
        Some(PropertyTrivia {
            trivia: self.trivia,
            end_comments: self.end_comments,
        })
    }
}

/// What the lines before an item hold: comments, blank lines, doc comment
/// lines and `@assume` lines (`prefix` of section 4.1).
#[derive(Default)]
struct Leading {
    comments: Vec<String>,
    blank: bool,
    docs: Vec<String>,
    doc_span: Option<Span>,
    assume: Vec<Assume>,
    assume_span: Option<Span>,
}

impl Leading {
    /// Before `}` or the end of the file: a prefix with no item is an error.
    fn check_end(&self) -> PResult<()> {
        if let Some(span) = self.doc_span {
            return Err(doc_error(span));
        }
        if let Some(span) = self.assume_span {
            return Err(assume_error(span));
        }
        Ok(())
    }

    fn into_ctx(self, first: bool) -> Ctx {
        Ctx {
            doc: (!self.docs.is_empty()).then(|| self.docs.join("\n")),
            doc_span: self.doc_span,
            trivia: Trivia {
                assume: self.assume,
                comments: self.comments,
                trailing_comment: None,
                // The formatter never writes a blank line before the first
                // item of a block, so the value is fixed to keep
                // `parse(format(x)) == parse(x)` (section 13.1).
                blank_line_before: self.blank && !first,
            },
            end_comments: None,
            multiline: false,
        }
    }
}

fn doc_error(span: Span) -> Diagnostic {
    Diagnostic::new(
        Code::E1031,
        span,
        "doc comment not followed by a declaration",
    )
    .label("`///` belongs directly above a declaration")
    .help("use `//`, or move the `///` lines directly above a declaration")
}

fn assume_error(span: Span) -> Diagnostic {
    Diagnostic::new(Code::E1029, span, "`@assume` not directly above an item")
        .help("write `@assume A1 \"text\"` directly above the line it is about")
}

/// The block an item opened.
struct BlockInfo {
    multiline: bool,
    open_comment: Option<String>,
    end_comments: Vec<String>,
}

/// One parsed item of a block with its trivia.
struct Item<T> {
    value: T,
    ctx: Ctx,
}

/// Moves the doc comment and trivia of an item into its node.
trait Decorate {
    fn decorate(&mut self, ctx: Ctx);
}

macro_rules! decorate_with_doc {
    ($($t:ty),* $(,)?) => {
        $(impl Decorate for $t {
            fn decorate(&mut self, ctx: Ctx) {
                self.doc = ctx.doc;
                self.trivia = ctx.trivia;
            }
        })*
    };
}

decorate_with_doc!(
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
    Trigger,
    Condition,
    Invariant,
    Goal,
);

impl Decorate for Component {
    fn decorate(&mut self, ctx: Ctx) {
        match self {
            Component::Enum(d) => d.decorate(ctx),
            Component::Token(d) => d.decorate(ctx),
            Component::Card(d) => d.decorate(ctx),
            Component::Counter(d) => d.decorate(ctx),
        }
    }
}

impl Decorate for Board {
    fn decorate(&mut self, ctx: Ctx) {
        match self {
            Board::Graph(d) => d.decorate(ctx),
            Board::Grid(d) => d.decorate(ctx),
        }
    }
}

impl Decorate for Stmt {
    fn decorate(&mut self, ctx: Ctx) {
        let trivia = match self {
            Stmt::Move(s) => &mut s.trivia,
            Stmt::Deal(s) => &mut s.trivia,
            Stmt::Shuffle(s) => &mut s.trivia,
            Stmt::Let(s) => &mut s.trivia,
            Stmt::LetRoll(s) => &mut s.trivia,
            Stmt::Assign(s) => &mut s.trivia,
            Stmt::If(s) => &mut s.trivia,
            Stmt::For(s) => &mut s.trivia,
        };
        *trivia = ctx.trivia;
    }
}

fn decorated<T: Decorate>(items: Vec<Item<T>>) -> Vec<T> {
    items
        .into_iter()
        .map(|it| {
            let mut v = it.value;
            v.decorate(it.ctx);
            v
        })
        .collect()
}

/// Adds the trivia of a property to `property_trivia` when not empty.
fn put_trivia(map: &mut PropertyTriviaMap, key: &str, ctx: Ctx) {
    if let Some(t) = ctx.property_trivia() {
        map.insert(key.to_owned(), t);
    }
}

// ---------------------------------------------------------------------------
// The parser.
// ---------------------------------------------------------------------------

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    eof: Token,
    /// Inner comments collected per item being parsed, innermost last.
    frames: Vec<Vec<String>>,
    /// Span of the last token consumed that is not a newline.
    last: Span,
    /// Nesting of expressions and blocks being parsed.
    depth: u32,
}

/// Deepest nesting of expressions and blocks, which bounds the depth of the
/// AST. The parser is recursive, and so are the consumers of the AST (drop,
/// serialisation, the validator, the engine), so without a limit a long run
/// of `(`, or a chain like `1 + 1 + ... + 1`, would overflow the stack
/// (N-8). Every block, parenthesised or argument expression, unary operator
/// and operator of a chain (`and`, `+`, `*`, `.`) counts one level. 64
/// levels fit in a 1 MiB stack in release builds and in the 2 MiB stack of
/// a test thread in debug builds.
pub const MAX_DEPTH: u32 = 64;

/// Property values, typed by key.
enum Prop {
    Str(String),
    Count(u64, u64),
    Expr(Expr),
    Zone(ZoneRef),
    Name(String),
    Names(Vec<String>),
    Bool(bool),
    Event(Event),
    Outcome(Outcome),
    Require(Vec<Require>),
    Stmts(Vec<Stmt>),
    Node(NodeType),
    Edge(EdgeType),
    Step(Step),
}

impl Parser {
    // -- tokens -----------------------------------------------------------

    fn tok(&self) -> &Token {
        self.toks.get(self.pos).unwrap_or(&self.eof)
    }

    fn peek(&self, n: usize) -> &Token {
        self.toks
            .get(self.pos.saturating_add(n))
            .unwrap_or(&self.eof)
    }

    fn advance(&mut self) -> Token {
        let t = self.tok().clone();
        if self.pos < self.toks.len() && !matches!(t.kind, Kind::Eof) {
            self.pos = self.pos.saturating_add(1);
            if !t.inner.is_empty()
                && let Some(frame) = self.frames.last_mut()
            {
                frame.extend(t.inner.iter().cloned());
            }
        }
        if !matches!(t.kind, Kind::Nl { .. }) {
            self.last = t.span;
        }
        t
    }

    fn at_kw(&self, kw: &str) -> bool {
        matches!(self.tok().kind, Kind::Keyword(k) if k == kw)
    }

    fn at_p(&self, p: Punct) -> bool {
        self.tok().kind == Kind::Punct(p)
    }

    fn peek_p(&self, n: usize, p: Punct) -> bool {
        self.peek(n).kind == Kind::Punct(p)
    }

    fn at_nl(&self) -> bool {
        matches!(self.tok().kind, Kind::Nl { .. })
    }

    fn at_eof(&self) -> bool {
        matches!(self.tok().kind, Kind::Eof)
    }

    // -- errors -----------------------------------------------------------

    fn unexpected(&self, expected: &str) -> Diagnostic {
        let t = self.tok();
        match &t.kind {
            Kind::Percent(_) | Kind::Pp(_) => {
                Diagnostic::new(Code::E1021, t.span, format!("`{}` outside `goals`", t.text))
                    .label("rules use integers")
                    .help("rules use integers, percentages belong in `goals`")
            }
            Kind::Doc(_) => doc_error(t.span),
            Kind::Annotation(_) => assume_error(t.span),
            Kind::Nl { .. } | Kind::Eof => Diagnostic::new(
                Code::E1010,
                t.span,
                format!("expected {expected}, found {}", t.describe()),
            )
            .help(format!("insert {expected} here")),
            _ => {
                let found = t.describe();
                Diagnostic::new(
                    Code::E1010,
                    t.span,
                    format!("expected {expected}, found {found}"),
                )
                .help(format!(
                    "insert {expected} before {found}, or remove {found}"
                ))
            }
        }
    }

    fn more_than_one(&self) -> Diagnostic {
        Diagnostic::new(Code::E1035, self.tok().span, "more than one item on a line")
            .label("a new item starts here")
            .help("put each item on its own line")
    }

    /// One level deeper; `E1038` beyond [`MAX_DEPTH`].
    fn enter(&mut self) -> PResult<()> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > MAX_DEPTH {
            return Err(Diagnostic::new(
                Code::E1038,
                self.tok().span,
                format!("nesting is deeper than {MAX_DEPTH} levels"),
            )
            .help("split the expression with `let`, or move nested blocks into a trigger"));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn no_doc(&self, ctx: &Ctx) -> PResult<()> {
        match ctx.doc_span {
            Some(span) => Err(doc_error(span)),
            None => Ok(()),
        }
    }

    fn expect_p(&mut self, p: Punct) -> PResult<Span> {
        if self.at_p(p) {
            Ok(self.advance().span)
        } else {
            Err(self.unexpected(&format!("`{}`", p.as_str())))
        }
    }

    fn expect_kw(&mut self, kw: &str) -> PResult<Span> {
        if self.at_kw(kw) {
            Ok(self.advance().span)
        } else {
            Err(self.unexpected(&format!("`{kw}`")))
        }
    }

    /// An identifier; a keyword here is `E1018`.
    fn ident(&mut self, what: &str) -> PResult<(String, Span)> {
        let t = self.tok().clone();
        match &t.kind {
            Kind::Ident(w) => {
                self.advance();
                Ok((w.clone(), t.span))
            }
            Kind::Keyword(k) => {
                Err(
                    Diagnostic::new(Code::E1018, t.span, format!("keyword `{k}` used as a name"))
                        .label("this word is reserved")
                        .help(format!("pick another name, for example `{k}_zone`")),
                )
            }
            _ => Err(self.unexpected(what)),
        }
    }

    fn string(&mut self) -> PResult<String> {
        let t = self.tok().clone();
        match t.kind {
            Kind::Str(s) => {
                self.advance();
                Ok(s)
            }
            _ => Err(self.unexpected("a string in double quotes")),
        }
    }

    fn int_lit(&mut self) -> PResult<u64> {
        let t = self.tok().clone();
        match t.kind {
            Kind::Int(v) => {
                self.advance();
                Ok(u64::try_from(v).unwrap_or(0))
            }
            _ => Err(self.unexpected("an integer")),
        }
    }

    // -- trivia -----------------------------------------------------------

    fn push_inner(&mut self, comment: String) {
        if let Some(frame) = self.frames.last_mut() {
            frame.push(comment);
        }
    }

    /// Skips newlines inside a list, keeping their comments as inner ones.
    fn skip_list_newlines(&mut self) {
        while let Kind::Nl { comment, .. } = &self.tok().kind {
            let comment = comment.clone();
            self.advance();
            if let Some(c) = comment {
                self.push_inner(c);
            }
        }
    }

    /// The `prefix` of an item and the comment and blank lines before it.
    fn leading(&mut self) -> PResult<Leading> {
        let mut lead = Leading::default();
        loop {
            let t = self.tok().clone();
            match t.kind {
                Kind::Nl { comment, .. } => {
                    if let Some(span) = lead.doc_span {
                        return Err(doc_error(span));
                    }
                    if let Some(span) = lead.assume_span {
                        return Err(assume_error(span));
                    }
                    match comment {
                        Some(c) => lead.comments.push(c),
                        None => lead.blank = true,
                    }
                    self.advance();
                }
                Kind::Doc(text) => {
                    if lead.assume_span.is_some() {
                        // Doc comment lines come before annotations.
                        return Err(doc_error(t.span));
                    }
                    lead.docs.push(text);
                    lead.doc_span.get_or_insert(t.span);
                    self.advance();
                    match self.tok().kind {
                        Kind::Nl { .. } => {
                            self.advance();
                        }
                        Kind::Eof => {}
                        _ => return Err(doc_error(t.span)),
                    }
                }
                Kind::Annotation(a) => {
                    lead.assume.push(Assume {
                        id: a.id,
                        text: a.text,
                        span: t.span,
                    });
                    lead.assume_span.get_or_insert(t.span);
                    self.advance();
                    match self.tok().kind {
                        Kind::Nl { .. } => {
                            self.advance();
                        }
                        Kind::Eof => {}
                        _ => return Err(assume_error(t.span)),
                    }
                }
                _ => return Ok(lead),
            }
        }
    }

    /// Consumes the end of an item's line and keeps its comment.
    fn end_item(&mut self, ctx: &mut Ctx) -> PResult<()> {
        let t = self.tok().clone();
        match t.kind {
            Kind::Nl { comment, .. } => {
                self.advance();
                if let Some(c) = comment {
                    if !ctx.multiline && ctx.trivia.trailing_comment.is_none() {
                        ctx.trivia.trailing_comment = Some(c);
                    } else {
                        // A comment after the closing `}` of a multi-line
                        // item has no place of its own (section 13.1).
                        ctx.trivia.comments.push(c);
                    }
                }
                Ok(())
            }
            Kind::Eof => Ok(()),
            Kind::Punct(Punct::RBrace) => {
                Err(
                    Diagnostic::new(Code::E1010, t.span, "expected end of line, found `}`")
                        .help("put `}` on its own line"),
                )
            }
            _ => Err(self.more_than_one()),
        }
    }

    // -- blocks -----------------------------------------------------------

    fn open_brace(&mut self) -> PResult<Span> {
        if self.at_p(Punct::LBrace) {
            return Ok(self.advance().span);
        }
        if self.at_nl() {
            let mut k = 0usize;
            loop {
                let t = self.peek(k);
                match t.kind {
                    Kind::Nl { .. } => k = k.saturating_add(1),
                    Kind::Punct(Punct::LBrace) => {
                        return Err(Diagnostic::new(
                            Code::E1011,
                            t.span,
                            "`{` must be on the same line as its header",
                        )
                        .help("move `{` to the end of the previous line"));
                    }
                    _ => break,
                }
            }
        }
        Err(self.unexpected("`{`"))
    }

    /// `block(X)` of section 4.1. `item` parses one X; it gets the doc
    /// comment and trivia collected so far and may add to them.
    fn block<T>(
        &mut self,
        item: impl FnMut(&mut Self, &mut Ctx) -> PResult<T>,
    ) -> PResult<(Vec<Item<T>>, BlockInfo)> {
        self.enter()?;
        let result = self.block_inner(item);
        self.leave();
        result
    }

    fn block_inner<T>(
        &mut self,
        mut item: impl FnMut(&mut Self, &mut Ctx) -> PResult<T>,
    ) -> PResult<(Vec<Item<T>>, BlockInfo)> {
        let open = self.open_brace()?;
        if self.at_p(Punct::RBrace) {
            return Err(
                Diagnostic::new(Code::E1010, open.to(self.tok().span), "empty block `{}`")
                    .label("a block has at least one item, or is written over two lines")
                    .help("put `}` on its own line, or remove the empty block"),
            );
        }
        if !self.at_nl() && !self.at_eof() {
            // One line, exactly one item, no prefix.
            let mut ctx = Ctx::default();
            self.frames.push(Vec::new());
            let value = item(self, &mut ctx);
            let inner = self.frames.pop().unwrap_or_default();
            let value = value?;
            ctx.trivia.comments.extend(inner);
            if self.at_p(Punct::RBrace) {
                self.advance();
                let info = BlockInfo {
                    multiline: false,
                    open_comment: None,
                    end_comments: Vec::new(),
                };
                return Ok((vec![Item { value, ctx }], info));
            }
            if self.at_nl() || self.at_eof() {
                return Err(Diagnostic::new(
                    Code::E1010,
                    self.tok().span,
                    format!("expected `}}`, found {}", self.tok().describe()),
                )
                .help("close the block on this line, or put the item on its own line"));
            }
            return Err(self.more_than_one());
        }
        let open_comment = match self.advance().kind {
            Kind::Nl { comment, .. } => comment,
            _ => None,
        };
        let mut items: Vec<Item<T>> = Vec::new();
        loop {
            let lead = self.leading()?;
            if self.at_p(Punct::RBrace) {
                lead.check_end()?;
                self.advance();
                let info = BlockInfo {
                    multiline: true,
                    open_comment,
                    end_comments: lead.comments,
                };
                return Ok((items, info));
            }
            if self.at_eof() {
                lead.check_end()?;
                return Err(Diagnostic::new(
                    Code::E1010,
                    self.tok().span,
                    "expected `}`, found end of file",
                )
                .label("the block is not closed")
                .help(format!(
                    "close the block opened at line {} with `}}`",
                    open.line
                )));
            }
            let mut ctx = lead.into_ctx(items.is_empty());
            self.frames.push(Vec::new());
            let value = item(self, &mut ctx);
            let inner = self.frames.pop().unwrap_or_default();
            let value = value?;
            ctx.trivia.comments.extend(inner);
            self.end_item(&mut ctx)?;
            items.push(Item { value, ctx });
        }
    }

    fn not_a_declaration(&self, owner: &str, keywords: &[&str]) -> Diagnostic {
        let list = keywords
            .iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(" or ");
        let t = self.tok();
        if let Kind::Ident(w) = &t.kind
            && self.peek_p(1, Punct::Colon)
        {
            return Diagnostic::new(
                Code::E1026,
                t.span,
                format!("unknown property `{w}` in `{owner}`"),
            )
            .help(format!("`{owner}` takes {list} declarations"));
        }
        self.unexpected(&list)
    }

    /// The key of a property (`IDENT :`) or the keyword of a sub-block or
    /// declaration allowed by `rules`.
    fn prop_key(&mut self, rules: &'static Rules) -> PResult<(&'static str, Span)> {
        let t = self.tok().clone();
        let unknown = |word: &str| {
            let mut help = format!("`{}` takes: {}", rules.owner, rules.order.join(", "));
            if let Some(c) = closest(word, rules.order) {
                help.push_str(&format!("; did you mean `{c}`?"));
            }
            Diagnostic::new(
                Code::E1026,
                t.span,
                format!("unknown property `{word}` in `{}`", rules.owner),
            )
            .help(help)
        };
        match &t.kind {
            Kind::Ident(w) => {
                let known = rules.order.iter().find(|k| *k == w).copied();
                if self.peek_p(1, Punct::Colon) {
                    let Some(key) = known else {
                        return Err(unknown(w));
                    };
                    self.advance();
                    self.advance();
                    return Ok((key, t.span));
                }
                if known.is_some() {
                    self.advance();
                    return Err(self.unexpected(&format!("`:` after `{w}`")));
                }
                Err(unknown(w))
            }
            Kind::Keyword(k) => {
                let Some(key) = rules.order.iter().find(|x| *x == k).copied() else {
                    return Err(unknown(k));
                };
                self.advance();
                Ok((key, t.span))
            }
            _ => Err(self.unexpected(&format!(
                "one of {}",
                rules
                    .order
                    .iter()
                    .map(|k| format!("`{k}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// A block of properties and sub-blocks checked against `rules`; `value`
    /// parses the value after the key.
    fn prop_block(
        &mut self,
        rules: &'static Rules,
        header: Span,
        mut value: impl FnMut(&mut Self, &'static str, &mut Ctx) -> PResult<Prop>,
    ) -> PResult<(Props, BlockInfo)> {
        let mut check = KeyCheck::new(rules);
        let (items, info) = self.block(|p, ctx| {
            let decl = matches!(p.tok().kind, Kind::Keyword("node" | "edge" | "step"));
            if !decl {
                p.no_doc(ctx)?;
            }
            let (key, span) = p.prop_key(rules)?;
            check.see(key, span)?;
            Ok((key, value(p, key, ctx)?))
        })?;
        check.finish(header)?;
        let out = items
            .into_iter()
            .map(|it| (it.value.0, it.value.1, it.ctx))
            .collect();
        Ok((out, info))
    }

    // -- file and sections --------------------------------------------------

    fn program(&mut self) -> PResult<Program> {
        self.frames.push(Vec::new());
        let lead = self.leading()?;
        lead.check_end()?;
        let header_comments = lead.comments;
        self.expect_kw("dsl")?;
        let dsl = match self.tok().kind {
            Kind::Int(v) => {
                self.advance();
                u64::try_from(v).unwrap_or(0)
            }
            _ => {
                return Err(Diagnostic::new(
                    Code::E1002,
                    self.tok().span,
                    "missing DSL version header",
                )
                .help("add `dsl 0` as the first line"));
            }
        };
        let header_trailing_comment = match self.tok().kind.clone() {
            Kind::Nl { comment, .. } => {
                self.advance();
                comment
            }
            Kind::Eof => None,
            _ => {
                return Err(
                    Diagnostic::new(Code::E1035, self.tok().span, "code after `dsl 0`")
                        .help("put each item on its own line"),
                );
            }
        };
        let mut program = Program {
            dsl,
            header_comments,
            header_trailing_comment,
            section_trivia: BTreeMap::new(),
            game: None,
            params: Vec::new(),
            players: None,
            components: Vec::new(),
            board: Vec::new(),
            zones: Vec::new(),
            setup: Vec::new(),
            turn: None,
            actions: Vec::new(),
            triggers: Vec::new(),
            end: Vec::new(),
            scoring: None,
            invariants: Vec::new(),
            goals: Vec::new(),
            end_comments: Vec::new(),
        };
        let mut seen: Vec<&'static str> = Vec::new();
        loop {
            let lead = self.leading()?;
            if self.at_eof() {
                lead.check_end()?;
                program.end_comments = lead.comments;
                program.end_comments.extend(self.eof.inner.iter().cloned());
                if let Some(frame) = self.frames.pop() {
                    program.end_comments.extend(frame);
                }
                return Ok(program);
            }
            let t = self.tok().clone();
            let name = match &t.kind {
                Kind::Keyword(k) if SECTIONS.contains(k) => *k,
                Kind::Keyword(w) => return Err(unknown_section(w, t.span)),
                Kind::Ident(w) => return Err(unknown_section(w, t.span)),
                _ => return Err(self.unexpected("a section such as `game` or `players`")),
            };
            if seen.contains(&name) {
                return Err(Diagnostic::new(
                    Code::E1023,
                    t.span,
                    format!("duplicate section `{name}`"),
                )
                .help(format!("merge the two `{name}` sections into one")));
            }
            let index = |s: &str| SECTIONS.iter().position(|x| *x == s).unwrap_or(0);
            if let Some(later) = seen.iter().find(|s| index(s) > index(name)) {
                return Err(Diagnostic::new(
                    Code::E1022,
                    t.span,
                    format!("section `{name}` is out of order"),
                )
                .label(format!("`{name}` comes before `{later}`"))
                .help(format!("move `{name}` above `{later}`")));
            }
            seen.push(name);
            if name != "game"
                && let Some(span) = lead.doc_span
            {
                return Err(doc_error(span));
            }
            // Sections are always separated by one blank line, so
            // `blank_line_before` carries nothing for them (section 13.1).
            let mut ctx = lead.into_ctx(true);
            self.frames.push(Vec::new());
            let result = self.section(name, &mut ctx, &mut program);
            let inner = self.frames.pop().unwrap_or_default();
            result?;
            ctx.trivia.comments.extend(inner);
            self.end_item(&mut ctx)?;
            if let Some(game) = program.game.as_mut().filter(|_| name == "game") {
                game.doc = ctx.doc.take();
                game.assume = core::mem::take(&mut ctx.trivia.assume);
            }
            let trivia = SectionTrivia {
                trivia: ctx.trivia,
                end_comments: ctx.end_comments.unwrap_or_default(),
            };
            if !trivia.trivia.is_empty() || !trivia.end_comments.is_empty() {
                program.section_trivia.insert(name.to_owned(), trivia);
            }
        }
    }

    fn section(&mut self, name: &str, ctx: &mut Ctx, program: &mut Program) -> PResult<()> {
        let start = self.advance().span;
        match name {
            "game" => {
                let (game_name, name_span) = self.ident("the game's name")?;
                let (items, info) =
                    self.prop_block(&GAME, start.to(name_span), |p, key, _| match key {
                        "title" => Ok(Prop::Str(p.string()?)),
                        _ => Err(p.unexpected("`title`")),
                    })?;
                ctx.absorb(&info);
                let mut title = String::new();
                let mut property_trivia = BTreeMap::new();
                for (key, prop, ictx) in items {
                    if let Prop::Str(s) = prop {
                        title = s;
                    }
                    put_trivia(&mut property_trivia, key, ictx);
                }
                program.game = Some(GameSection {
                    name: game_name,
                    title,
                    doc: None,
                    assume: Vec::new(),
                    property_trivia,
                    span: start.to(self.last),
                });
            }
            "params" => {
                let items =
                    self.decl_block_absorbed(ctx, "params", &["param"], |p, _| p.param_decl())?;
                program.params = decorated(items);
            }
            "players" => {
                let (items, info) = self.prop_block(&PLAYERS, start, |p, key, _| match key {
                    "count" => {
                        let min = p.int_lit()?;
                        let max = if p.at_kw("to") {
                            p.advance();
                            p.int_lit()?
                        } else {
                            min
                        };
                        Ok(Prop::Count(min, max))
                    }
                    _ => Err(p.unexpected("`count`")),
                })?;
                ctx.absorb(&info);
                let (mut min, mut max) = (0, 0);
                let mut property_trivia = BTreeMap::new();
                for (key, prop, ictx) in items {
                    if let Prop::Count(a, b) = prop {
                        (min, max) = (a, b);
                    }
                    put_trivia(&mut property_trivia, key, ictx);
                }
                program.players = Some(Players {
                    min,
                    max,
                    property_trivia,
                    span: start.to(self.last),
                });
            }
            "components" => {
                let items = self.decl_block_absorbed(
                    ctx,
                    "components",
                    &["enum", "token", "card", "counter"],
                    |p, ictx| p.component_decl(ictx),
                )?;
                program.components = decorated(items);
            }
            "board" => {
                let items =
                    self.decl_block_absorbed(ctx, "board", &["graph", "grid"], |p, ictx| {
                        p.board_decl(ictx)
                    })?;
                program.board = decorated(items);
            }
            "zones" => {
                let items =
                    self.decl_block_absorbed(ctx, "zones", &["zone"], |p, ictx| p.zone_decl(ictx))?;
                program.zones = decorated(items);
            }
            "setup" => {
                let (body, info) = self.stmt_block()?;
                ctx.absorb(&info);
                program.setup = body;
            }
            "turn" => program.turn = Some(self.turn_section(start, ctx)?),
            "actions" => {
                let items = self.decl_block_absorbed(ctx, "actions", &["action"], |p, ictx| {
                    p.action_decl(ictx)
                })?;
                program.actions = decorated(items);
            }
            "triggers" => {
                let items =
                    self.decl_block_absorbed(ctx, "triggers", &["trigger"], |p, ictx| {
                        p.trigger_decl(ictx)
                    })?;
                program.triggers = decorated(items);
            }
            "end" => {
                let items = self.decl_block_absorbed(ctx, "end", &["condition"], |p, ictx| {
                    p.condition_decl(ictx)
                })?;
                program.end = decorated(items);
            }
            "scoring" => program.scoring = Some(self.scoring_section(start, ctx)?),
            "invariants" => {
                let items =
                    self.decl_block_absorbed(ctx, "invariants", &["invariant"], |p, _| {
                        p.invariant_decl()
                    })?;
                program.invariants = decorated(items);
            }
            _ => {
                let items =
                    self.decl_block_absorbed(ctx, "goals", &["goal"], |p, _| p.goal_decl())?;
                program.goals = decorated(items);
            }
        }
        Ok(())
    }

    /// [`Parser::decl_block`] whose block trivia go to `ctx`.
    fn decl_block_absorbed<T>(
        &mut self,
        ctx: &mut Ctx,
        owner: &str,
        keywords: &[&str],
        mut decl: impl FnMut(&mut Self, &mut Ctx) -> PResult<T>,
    ) -> PResult<Vec<Item<T>>> {
        let (items, info) = self.block(|p, ictx| {
            if keywords.iter().any(|k| p.at_kw(k)) {
                return decl(p, ictx);
            }
            Err(p.not_a_declaration(owner, keywords))
        })?;
        ctx.absorb(&info);
        Ok(items)
    }

    fn turn_section(&mut self, start: Span, ctx: &mut Ctx) -> PResult<Turn> {
        let (items, info) = self.prop_block(&TURN, start, |p, key, ictx| match key {
            "order" => Ok(Prop::Name(p.ident("a turn order such as `seats`")?.0)),
            "step" => Ok(Prop::Step(p.step_decl(ictx)?)),
            _ => Err(p.unexpected("`order` or `step`")),
        })?;
        ctx.absorb(&info);
        let mut order = String::new();
        let mut steps = Vec::new();
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match prop {
                Prop::Step(mut s) => {
                    s.decorate(ictx);
                    steps.push(s);
                }
                Prop::Name(n) => {
                    order = n;
                    put_trivia(&mut property_trivia, key, ictx);
                }
                _ => {}
            }
        }
        Ok(Turn {
            order,
            steps,
            property_trivia,
            span: start.to(self.last),
        })
    }

    fn scoring_section(&mut self, start: Span, ctx: &mut Ctx) -> PResult<Scoring> {
        let (items, info) = self.prop_block(&SCORING, start, |p, key, ictx| match key {
            "final" => {
                let (body, info) = p.stmt_block()?;
                ictx.absorb(&info);
                Ok(Prop::Stmts(body))
            }
            "rank_by" => Ok(Prop::Names(p.name_sequence()?)),
            _ => Err(p.unexpected("`final` or `rank_by`")),
        })?;
        ctx.absorb(&info);
        let mut final_block = None;
        let mut rank_by = Vec::new();
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match prop {
                Prop::Stmts(b) => final_block = Some(b),
                Prop::Names(n) => rank_by = n,
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        Ok(Scoring {
            final_block,
            rank_by,
            property_trivia,
            span: start.to(self.last),
        })
    }

    // -- declarations -------------------------------------------------------

    /// `name` after the declaration keyword, and `per K` if allowed.
    fn decl_head(&mut self, per: bool) -> PResult<(String, Option<String>, Span)> {
        let (name, span) = self.ident("a name")?;
        let key = if per && self.at_kw("per") {
            self.advance();
            Some(self.ident("a key type after `per`")?.0)
        } else {
            None
        };
        Ok((name, key, span))
    }

    fn signed_int(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        if self.at_p(Punct::Minus) {
            self.advance();
            let inner = self.int_expr()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(inner),
                span: start.to(self.last),
            });
        }
        self.int_expr()
    }

    fn int_expr(&mut self) -> PResult<Expr> {
        let t = self.tok().clone();
        match t.kind {
            Kind::Int(value) => {
                self.advance();
                Ok(Expr::Int {
                    value,
                    span: t.span,
                })
            }
            _ => Err(self.unexpected("an integer")),
        }
    }

    fn param_decl(&mut self) -> PResult<Param> {
        let start = self.advance().span;
        let (name, _) = self.ident("the param's name")?;
        self.expect_p(Punct::Colon)?;
        let tstart = self.tok().span;
        let ty = if self.at_kw("int") {
            self.advance();
            let min = self.signed_int()?;
            self.expect_kw("to")?;
            let max = self.signed_int()?;
            Type::IntType {
                min: Box::new(min),
                max: Box::new(max),
                span: tstart.to(self.last),
            }
        } else if self.at_kw("bool") {
            self.advance();
            Type::BoolType { span: tstart }
        } else {
            return Err(self.unexpected("`int` or `bool`"));
        };
        self.expect_p(Punct::Assign)?;
        let default = if self.at_kw("true") || self.at_kw("false") {
            let t = self.advance();
            Expr::Bool {
                value: t.text == "true",
                span: t.span,
            }
        } else {
            self.signed_int()?
        };
        Ok(Param {
            name,
            ty,
            default,
            doc: None,
            trivia: Trivia::default(),
            span: start.to(self.last),
        })
    }

    /// `{ a, b }` of enums and node types.
    fn name_list(&mut self) -> PResult<Vec<String>> {
        self.open_brace()?;
        self.skip_list_newlines();
        let mut names = vec![self.ident("a name")?.0];
        loop {
            if !self.at_p(Punct::Comma) {
                break;
            }
            self.advance();
            self.skip_list_newlines();
            if self.at_p(Punct::RBrace) {
                break;
            }
            names.push(self.ident("a name")?.0);
        }
        self.skip_list_newlines();
        if !self.at_p(Punct::RBrace) {
            return Err(self.unexpected("`,` or `}`"));
        }
        self.advance();
        Ok(names)
    }

    /// `a, b, c` of `choose:` and `rank_by:`.
    fn name_sequence(&mut self) -> PResult<Vec<String>> {
        let mut names = vec![self.ident("a name")?.0];
        while self.at_p(Punct::Comma) {
            self.advance();
            names.push(self.ident("a name")?.0);
        }
        Ok(names)
    }

    fn ty(&mut self) -> PResult<Type> {
        let start = self.tok().span;
        if self.at_kw("int") {
            self.advance();
            let min = self.arith()?;
            self.expect_kw("to")?;
            let max = self.arith()?;
            return Ok(Type::IntType {
                min: Box::new(min),
                max: Box::new(max),
                span: start.to(self.last),
            });
        }
        if self.at_kw("bool") {
            self.advance();
            return Ok(Type::BoolType { span: start });
        }
        let (name, span) = self.ident("a type")?;
        Ok(Type::NamedType { name, span })
    }

    /// The fields after `(`, up to and including `)`.
    fn fields(&mut self) -> PResult<Vec<Field>> {
        let mut out = Vec::new();
        loop {
            let (name, start) = self.ident("a field name")?;
            self.expect_p(Punct::Colon)?;
            let ty = self.ty()?;
            out.push(Field {
                name,
                ty,
                span: start.to(self.last),
            });
            if !self.at_p(Punct::Comma) {
                break;
            }
            self.advance();
            if self.at_p(Punct::RParen) {
                break;
            }
        }
        self.expect_p(Punct::RParen)?;
        Ok(out)
    }

    fn component_props(
        &mut self,
        rules: &'static Rules,
        header: Span,
        ctx: &mut Ctx,
    ) -> PResult<(Option<Expr>, ZoneRef, Vec<String>, PropertyTriviaMap)> {
        let (items, info) = self.prop_block(rules, header, |p, key, _| match key {
            "copies" => Ok(Prop::Expr(p.expr()?)),
            "start" => Ok(Prop::Zone(p.zone_ref()?)),
            _ => Err(p.unexpected("`copies` or `start`")),
        })?;
        ctx.absorb(&info);
        let mut copies = None;
        let mut start = None;
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match prop {
                Prop::Expr(e) => copies = Some(e),
                Prop::Zone(z) => start = Some(z),
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        let start = start.ok_or_else(|| {
            Diagnostic::new(Code::E1027, header, "missing required property `start`")
                .help(missing_help("start"))
        })?;
        Ok((copies, start, info.end_comments, property_trivia))
    }

    fn component_decl(&mut self, ctx: &mut Ctx) -> PResult<Component> {
        let t = self.advance();
        let start = t.span;
        match t.text.as_str() {
            "enum" => {
                let (name, _, _) = self.decl_head(false)?;
                let values = self.name_list()?;
                Ok(Component::Enum(EnumDecl {
                    name,
                    values,
                    doc: None,
                    trivia: Trivia::default(),
                    span: start.to(self.last),
                }))
            }
            "token" => {
                let (name, _, name_span) = self.decl_head(false)?;
                let (copies, zone, end_comments, property_trivia) =
                    self.component_props(&TOKEN, start.to(name_span), ctx)?;
                Ok(Component::Token(TokenDecl {
                    name,
                    copies,
                    start: zone,
                    doc: None,
                    trivia: Trivia::default(),
                    end_comments,
                    property_trivia,
                    span: start.to(self.last),
                }))
            }
            "card" => {
                let (name, _, name_span) = self.decl_head(false)?;
                self.expect_p(Punct::LParen)?;
                let fields = self.fields()?;
                let (copies, zone, end_comments, property_trivia) =
                    self.component_props(&CARD, start.to(name_span), ctx)?;
                Ok(Component::Card(CardDecl {
                    name,
                    fields,
                    copies,
                    start: zone,
                    doc: None,
                    trivia: Trivia::default(),
                    end_comments,
                    property_trivia,
                    span: start.to(self.last),
                }))
            }
            _ => {
                let (name, per, _) = self.decl_head(true)?;
                self.expect_p(Punct::Colon)?;
                self.expect_kw("int")?;
                let min = self.arith()?;
                self.expect_kw("to")?;
                let max = self.arith()?;
                self.expect_p(Punct::Assign)?;
                let default = self.arith()?;
                Ok(Component::Counter(CounterDecl {
                    name,
                    per,
                    min,
                    max,
                    default,
                    doc: None,
                    trivia: Trivia::default(),
                    span: start.to(self.last),
                }))
            }
        }
    }

    fn board_decl(&mut self, ctx: &mut Ctx) -> PResult<Board> {
        let t = self.advance();
        let start = t.span;
        let (name, _, name_span) = self.decl_head(false)?;
        let header = start.to(name_span);
        if t.text == "graph" {
            let (items, info) = self.prop_block(&GRAPH, header, |p, key, ictx| match key {
                "node" => Ok(Prop::Node(p.node_decl()?)),
                "edge" => Ok(Prop::Edge(p.edge_decl(ictx)?)),
                _ => Err(p.unexpected("`node` or `edge`")),
            })?;
            ctx.absorb(&info);
            let mut nodes = Vec::new();
            let mut edges = Vec::new();
            for (_, prop, ictx) in items {
                match prop {
                    Prop::Node(mut n) => {
                        n.decorate(ictx);
                        nodes.push(n);
                    }
                    Prop::Edge(mut e) => {
                        e.decorate(ictx);
                        edges.push(e);
                    }
                    _ => {}
                }
            }
            return Ok(Board::Graph(GraphDecl {
                name,
                nodes,
                edges,
                doc: None,
                trivia: Trivia::default(),
                end_comments: info.end_comments,
                span: start.to(self.last),
            }));
        }
        let (items, info) = self.prop_block(&GRID, header, |p, key, _| match key {
            "cell" => Ok(Prop::Name(p.ident("a cell type name")?.0)),
            "width" | "height" => Ok(Prop::Expr(p.arith()?)),
            _ => Err(p.unexpected("`cell`, `width` or `height`")),
        })?;
        ctx.absorb(&info);
        let mut cell = String::new();
        let mut width = None;
        let mut height = None;
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match (key, prop) {
                (_, Prop::Name(n)) => cell = n,
                ("width", Prop::Expr(e)) => width = Some(e),
                (_, Prop::Expr(e)) => height = Some(e),
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        let missing = |key: &str| {
            Diagnostic::new(
                Code::E1027,
                header,
                format!("missing required property `{key}` in `grid`"),
            )
            .help(missing_help(key))
        };
        Ok(Board::Grid(GridDecl {
            name,
            cell,
            width: width.ok_or_else(|| missing("width"))?,
            height: height.ok_or_else(|| missing("height"))?,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: start.to(self.last),
        }))
    }

    fn node_decl(&mut self) -> PResult<NodeType> {
        let start = self.last;
        let (name, _, _) = self.decl_head(false)?;
        let values = self.name_list()?;
        Ok(NodeType {
            name,
            values,
            doc: None,
            trivia: Trivia::default(),
            span: start.to(self.last),
        })
    }

    fn edge_decl(&mut self, ctx: &mut Ctx) -> PResult<EdgeType> {
        let start = self.last;
        let (name, _, _) = self.decl_head(false)?;
        let (items, info) = self.block(|p, _| {
            let (ename, estart) = p.ident("an edge name")?;
            p.expect_p(Punct::Colon)?;
            let (a, _) = p.ident("the first end node")?;
            p.expect_p(Punct::Comma)?;
            let (b, _) = p.ident("the second end node")?;
            Ok(Edge {
                name: ename,
                a,
                b,
                doc: None,
                trivia: Trivia::default(),
                span: estart.to(p.last),
            })
        })?;
        ctx.absorb(&info);
        Ok(EdgeType {
            name,
            edges: decorated(items),
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            span: start.to(self.last),
        })
    }

    fn zone_decl(&mut self, ctx: &mut Ctx) -> PResult<Zone> {
        let start = self.advance().span;
        let (name, per, name_span) = self.decl_head(true)?;
        let (items, info) = self.prop_block(&ZONE, start.to(name_span), |p, key, _| match key {
            "visibility" => Ok(Prop::Name(p.ident("`public`, `owner` or `hidden`")?.0)),
            "ordered" => {
                if p.at_kw("true") || p.at_kw("false") {
                    Ok(Prop::Bool(p.advance().text == "true"))
                } else {
                    Err(p.unexpected("`true` or `false`"))
                }
            }
            _ => Err(p.unexpected("`visibility` or `ordered`")),
        })?;
        ctx.absorb(&info);
        let mut visibility = String::new();
        let mut ordered = false;
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match prop {
                Prop::Name(n) => visibility = n,
                Prop::Bool(b) => ordered = b,
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        Ok(Zone {
            name,
            per,
            visibility,
            ordered,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: start.to(self.last),
        })
    }

    fn step_decl(&mut self, ctx: &mut Ctx) -> PResult<Step> {
        let start = self.last;
        let (name, _, name_span) = self.decl_head(false)?;
        let (items, info) = self.prop_block(&STEP, start.to(name_span), |p, key, _| match key {
            "choose" => Ok(Prop::Names(p.name_sequence()?)),
            _ => Err(p.unexpected("`choose`")),
        })?;
        ctx.absorb(&info);
        let mut choose = Vec::new();
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            if let Prop::Names(n) = prop {
                choose = n;
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        Ok(Step {
            name,
            choose,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: start.to(self.last),
        })
    }

    fn action_decl(&mut self, ctx: &mut Ctx) -> PResult<Action> {
        let start = self.advance().span;
        let (name, _, name_span) = self.decl_head(false)?;
        let mut params = Vec::new();
        if self.at_p(Punct::LParen) {
            if self.peek_p(1, Punct::RParen) {
                let open = self.tok().span;
                let close = self.peek(1).span;
                return Err(Diagnostic::new(
                    Code::E1034,
                    open.to(close),
                    "empty parentheses after an action name",
                )
                .help("remove `()`"));
            }
            self.advance();
            params = self.fields()?;
        }
        let (items, info) =
            self.prop_block(&ACTION, start.to(name_span), |p, key, ictx| match key {
                "require" => {
                    let (items, info) = p.block(|p, rctx| {
                        p.no_doc(rctx)?;
                        p.expr()
                    })?;
                    ictx.absorb(&info);
                    Ok(Prop::Require(
                        items
                            .into_iter()
                            .map(|it| Require {
                                expr: it.value,
                                trivia: it.ctx.trivia,
                            })
                            .collect(),
                    ))
                }
                "cost" | "effect" => {
                    let (body, info) = p.stmt_block()?;
                    ictx.absorb(&info);
                    Ok(Prop::Stmts(body))
                }
                _ => Err(p.unexpected("`require`, `cost` or `effect`")),
            })?;
        ctx.absorb(&info);
        let mut require = Vec::new();
        let mut cost = None;
        let mut effect = None;
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match (key, prop) {
                (_, Prop::Require(r)) => require = r,
                ("cost", Prop::Stmts(b)) => cost = Some(b),
                (_, Prop::Stmts(b)) => effect = Some(b),
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        Ok(Action {
            name,
            params,
            require,
            cost,
            effect,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: start.to(self.last),
        })
    }

    fn trigger_decl(&mut self, ctx: &mut Ctx) -> PResult<Trigger> {
        let start = self.advance().span;
        let (name, per, name_span) = self.decl_head(true)?;
        let header = start.to(name_span);
        let (items, info) = self.prop_block(&TRIGGER, header, |p, key, ictx| match key {
            "on" => {
                let estart = p.tok().span;
                let (event, _) = p.ident("an event such as `emptied`")?;
                p.expect_p(Punct::LParen)?;
                let zone = p.zone_ref()?;
                p.expect_p(Punct::RParen)?;
                Ok(Prop::Event(Event {
                    event,
                    zone,
                    span: estart.to(p.last),
                }))
            }
            "when" => Ok(Prop::Expr(p.expr()?)),
            "effect" => {
                let (body, info) = p.stmt_block()?;
                ictx.absorb(&info);
                Ok(Prop::Stmts(body))
            }
            _ => Err(p.unexpected("`on`, `when` or `effect`")),
        })?;
        ctx.absorb(&info);
        let mut on = None;
        let mut when = None;
        let mut effect = None;
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match prop {
                Prop::Event(e) => on = Some(e),
                Prop::Expr(e) => when = Some(e),
                Prop::Stmts(b) => effect = Some(b),
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        let missing = |key: &str| {
            Diagnostic::new(
                Code::E1027,
                header,
                format!("missing required property `{key}` in `trigger`"),
            )
            .help(missing_help(key))
        };
        Ok(Trigger {
            name,
            per,
            on: on.ok_or_else(|| missing("on"))?,
            when,
            effect: effect.ok_or_else(|| missing("effect"))?,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: start.to(self.last),
        })
    }

    fn condition_decl(&mut self, ctx: &mut Ctx) -> PResult<Condition> {
        let start = self.advance().span;
        let (name, per, name_span) = self.decl_head(true)?;
        let header = start.to(name_span);
        let (items, info) = self.prop_block(&CONDITION, header, |p, key, _| match key {
            "when" => Ok(Prop::Expr(p.expr()?)),
            "outcome" => {
                let ostart = p.tok().span;
                let (kind, _) = p.ident("`win`, `lose`, `draw` or `by_score`")?;
                let player = if p.at_p(Punct::LParen) {
                    p.advance();
                    let e = p.expr()?;
                    p.expect_p(Punct::RParen)?;
                    Some(e)
                } else {
                    None
                };
                Ok(Prop::Outcome(Outcome {
                    kind,
                    player,
                    span: ostart.to(p.last),
                }))
            }
            _ => Err(p.unexpected("`when` or `outcome`")),
        })?;
        ctx.absorb(&info);
        let mut when = None;
        let mut outcome = None;
        let mut property_trivia = BTreeMap::new();
        for (key, prop, ictx) in items {
            match prop {
                Prop::Expr(e) => when = Some(e),
                Prop::Outcome(o) => outcome = Some(o),
                _ => {}
            }
            put_trivia(&mut property_trivia, key, ictx);
        }
        let missing = |key: &str| {
            Diagnostic::new(
                Code::E1027,
                header,
                format!("missing required property `{key}` in `condition`"),
            )
            .help(missing_help(key))
        };
        Ok(Condition {
            name,
            per,
            when: when.ok_or_else(|| missing("when"))?,
            outcome: outcome.ok_or_else(|| missing("outcome"))?,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: start.to(self.last),
        })
    }

    fn invariant_decl(&mut self) -> PResult<Invariant> {
        let start = self.advance().span;
        let (name, _) = self.ident("the invariant's name")?;
        self.expect_p(Punct::Colon)?;
        let expr = self.expr()?;
        Ok(Invariant {
            name,
            expr,
            doc: None,
            trivia: Trivia::default(),
            span: start.to(self.last),
        })
    }

    // -- goals (section 4.5) ------------------------------------------------

    fn goal_decl(&mut self) -> PResult<Goal> {
        let start = self.advance().span;
        let (name, _) = self.ident("the goal's name")?;
        self.expect_p(Punct::Colon)?;
        let mstart = self.tok().span;
        let (mname, _) = self.ident("a metric")?;
        let mut args = Vec::new();
        if self.at_p(Punct::LParen) {
            self.advance();
            loop {
                args.push(self.metric_arg()?);
                if !self.at_p(Punct::Comma) {
                    break;
                }
                self.advance();
            }
            self.expect_p(Punct::RParen)?;
        }
        let metric = Metric {
            name: mname,
            args,
            span: mstart.to(self.last),
        };
        let (op, value, min, max) = if self.at_kw("in") {
            self.advance();
            let min = self.goal_value()?;
            self.expect_kw("to")?;
            let max = self.goal_value()?;
            (GoalOp::In, None, Some(min), Some(max))
        } else {
            let op = match self.tok().kind {
                Kind::Punct(Punct::EqEq) => GoalOp::Eq,
                Kind::Punct(Punct::NotEq) => GoalOp::Ne,
                Kind::Punct(Punct::Lt) => GoalOp::Lt,
                Kind::Punct(Punct::Le) => GoalOp::Le,
                Kind::Punct(Punct::Gt) => GoalOp::Gt,
                Kind::Punct(Punct::Ge) => GoalOp::Ge,
                Kind::Punct(Punct::Assign) => return Err(self.assign_in_condition()),
                _ => return Err(self.unexpected("a comparison or `in`")),
            };
            self.advance();
            (op, Some(self.goal_value()?), None, None)
        };
        Ok(Goal {
            name,
            metric,
            op,
            value,
            min,
            max,
            doc: None,
            trivia: Trivia::default(),
            span: start.to(self.last),
        })
    }

    fn metric_arg(&mut self) -> PResult<MetricArg> {
        let start = self.tok().span;
        if let Kind::Ident(name) = self.tok().kind.clone() {
            self.advance();
            if !self.at_p(Punct::Colon) {
                return Ok(MetricArg {
                    name: None,
                    value: Some(MetricValue::Name(name)),
                    span: start,
                });
            }
            self.advance();
            let value = if let Kind::Ident(v) = self.tok().kind.clone() {
                self.advance();
                MetricValue::Name(v)
            } else {
                MetricValue::Value(self.goal_value()?)
            };
            return Ok(MetricArg {
                name: Some(name),
                value: Some(value),
                span: start.to(self.last),
            });
        }
        let value = self.goal_value()?;
        Ok(MetricArg {
            name: None,
            value: Some(MetricValue::Value(value)),
            span: start.to(self.last),
        })
    }

    fn goal_value(&mut self) -> PResult<GoalValue> {
        let start = self.tok().span;
        let negative = self.at_p(Punct::Minus);
        if negative {
            self.advance();
        }
        let (value, unit) = match self.tok().kind {
            Kind::Int(v) => (v, None),
            Kind::Percent(v) => (v, Some(GoalUnit::Percent)),
            Kind::Pp(v) => (v, Some(GoalUnit::Pp)),
            _ => return Err(self.unexpected("a number, a percentage such as `55%` or `3pp`")),
        };
        self.advance();
        // Literals are at most 2^53 - 1, so the negation cannot fail.
        let value = if negative {
            value.checked_neg().unwrap_or(value)
        } else {
            value
        };
        Ok(GoalValue {
            value,
            unit,
            span: start.to(self.last),
        })
    }

    // -- statements (section 4.3) -------------------------------------------

    fn stmt_block(&mut self) -> PResult<(Vec<Stmt>, BlockInfo)> {
        let (items, info) = self.block(|p, ctx| {
            p.no_doc(ctx)?;
            p.statement(ctx)
        })?;
        Ok((decorated(items), info))
    }

    fn zone_ref(&mut self) -> PResult<ZoneRef> {
        let (zone, start) = self.ident("a zone")?;
        let key = if self.at_p(Punct::LParen) {
            self.advance();
            let e = self.expr()?;
            self.expect_p(Punct::RParen)?;
            Some(e)
        } else {
            None
        };
        Ok(ZoneRef {
            zone,
            key,
            span: start.to(self.last),
        })
    }

    fn amount(&mut self) -> PResult<Amount> {
        if self.at_kw("all") && !self.peek_p(1, Punct::LParen) {
            self.advance();
            return Ok(Amount::All);
        }
        Ok(Amount::Expr(self.arith()?))
    }

    /// One statement. Each kind has its own function, so that the frame of
    /// this one, which nested blocks repeat on the stack, stays small.
    fn statement(&mut self, ctx: &mut Ctx) -> PResult<Stmt> {
        let start = self.tok().span;
        let assignment_follows = matches!(
            self.peek(1).kind,
            Kind::Punct(Punct::LParen | Punct::Assign | Punct::PlusAssign | Punct::MinusAssign)
        );
        match &self.tok().kind {
            Kind::Keyword("move") => self.move_stmt(start),
            Kind::Keyword("deal") => self.deal_stmt(start),
            Kind::Keyword("shuffle") => self.shuffle_stmt(start),
            Kind::Keyword("let") => self.let_stmt(start),
            Kind::Keyword("if") => self.if_stmt(ctx),
            Kind::Keyword("for") => self.for_stmt(start, ctx),
            Kind::Keyword("else") => Err(else_error(start)),
            Kind::Keyword("roll") => Err(roll_error(start)),
            // `end = 3`: a keyword where a counter name belongs.
            Kind::Keyword(_) if assignment_follows => Err(self.keyword_as_name()),
            Kind::Keyword(_) => Err(self.unexpected("a statement")),
            Kind::Ident(w)
                if matches!(w.as_str(), "elif" | "elsif" | "elseif") && !assignment_follows =>
            {
                Err(elif_error(w, start))
            }
            Kind::Ident(_) => self.assign(),
            _ => Err(self.unexpected("a statement")),
        }
    }

    fn keyword_as_name(&self) -> Diagnostic {
        let t = self.tok();
        Diagnostic::new(
            Code::E1018,
            t.span,
            format!("keyword `{}` used as a name", t.text),
        )
        .label("this word is reserved")
        .help(format!("pick another name, for example `{}_zone`", t.text))
    }

    fn move_stmt(&mut self, start: Span) -> PResult<Stmt> {
        self.advance();
        let amount = self.amount()?;
        self.expect_kw("from")?;
        let from = self.zone_ref()?;
        self.expect_kw("to")?;
        let bottom = self.at_kw("bottom");
        if bottom {
            self.advance();
            self.expect_kw("of")?;
        }
        let to = self.zone_ref()?;
        Ok(Stmt::Move(Move {
            amount,
            from,
            to,
            bottom,
            trivia: Trivia::default(),
            span: start.to(self.last),
        }))
    }

    fn deal_stmt(&mut self, start: Span) -> PResult<Stmt> {
        self.advance();
        let amount = self.amount()?;
        self.expect_kw("from")?;
        let from = self.zone_ref()?;
        self.expect_kw("to")?;
        let (to, _) = self.ident("a zone")?;
        Ok(Stmt::Deal(Deal {
            amount,
            from,
            to,
            trivia: Trivia::default(),
            span: start.to(self.last),
        }))
    }

    fn shuffle_stmt(&mut self, start: Span) -> PResult<Stmt> {
        self.advance();
        let zone = self.zone_ref()?;
        Ok(Stmt::Shuffle(Shuffle {
            zone,
            trivia: Trivia::default(),
            span: start.to(self.last),
        }))
    }

    fn let_stmt(&mut self, start: Span) -> PResult<Stmt> {
        self.advance();
        let (name, _) = self.ident("a name")?;
        self.expect_p(Punct::Assign)?;
        if self.at_kw("roll") {
            self.advance();
            let min = self.arith()?;
            self.expect_kw("to")?;
            let max = self.arith()?;
            return Ok(Stmt::LetRoll(LetRoll {
                name,
                min,
                max,
                trivia: Trivia::default(),
                span: start.to(self.last),
            }));
        }
        let value = self.expr()?;
        Ok(Stmt::Let(Let {
            name,
            value,
            trivia: Trivia::default(),
            span: start.to(self.last),
        }))
    }

    fn for_stmt(&mut self, start: Span, ctx: &mut Ctx) -> PResult<Stmt> {
        self.advance();
        let (var, _) = self.ident("a loop variable")?;
        self.expect_kw("in")?;
        let over = self.set_expr()?;
        let (body, info) = self.stmt_block()?;
        ctx.absorb(&info);
        Ok(Stmt::For(For {
            var,
            over,
            body,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            span: start.to(self.last),
        }))
    }

    fn assign(&mut self) -> PResult<Stmt> {
        let (name, start) = self.ident("a counter")?;
        let key = if self.at_p(Punct::LParen) {
            self.advance();
            let e = self.expr()?;
            self.expect_p(Punct::RParen)?;
            Some(e)
        } else {
            None
        };
        let target = Target {
            name,
            key,
            span: start.to(self.last),
        };
        let op = match self.tok().kind {
            Kind::Punct(Punct::Assign) => AssignOp::Set,
            Kind::Punct(Punct::PlusAssign) => AssignOp::Add,
            Kind::Punct(Punct::MinusAssign) => AssignOp::Sub,
            _ => return Err(self.unexpected("`=`, `+=` or `-=`")),
        };
        self.advance();
        let value = self.expr()?;
        Ok(Stmt::Assign(Assign {
            target,
            op,
            value,
            trivia: Trivia::default(),
            span: start.to(self.last),
        }))
    }

    fn if_stmt(&mut self, ctx: &mut Ctx) -> PResult<Stmt> {
        let start = self.advance().span;
        let cond = self.expr()?;
        let (body, info) = self.stmt_block()?;
        ctx.absorb(&info);
        let mut branches = vec![IfBranch {
            cond,
            body,
            end_comments: info.end_comments,
            span: start.to(self.last),
        }];
        let mut else_branch = None;
        while self.at_kw("else") {
            let bstart = self.advance().span;
            if self.at_kw("if") {
                self.advance();
                let cond = self.expr()?;
                let (body, info) = self.stmt_block()?;
                ctx.absorb_more(&info);
                branches.push(IfBranch {
                    cond,
                    body,
                    end_comments: info.end_comments,
                    span: bstart.to(self.last),
                });
                continue;
            }
            let (body, info) = self.stmt_block()?;
            ctx.absorb_more(&info);
            else_branch = Some(ElseBranch {
                body,
                end_comments: info.end_comments,
                span: bstart.to(self.last),
            });
            break;
        }
        let t = self.tok().clone();
        if let Kind::Ident(w) = &t.kind
            && matches!(w.as_str(), "elif" | "elsif" | "elseif")
        {
            return Err(elif_error(w, t.span));
        }
        if self.at_nl() {
            let mut k = 0usize;
            while matches!(self.peek(k).kind, Kind::Nl { .. }) {
                k = k.saturating_add(1);
            }
            let next = self.peek(k);
            if matches!(next.kind, Kind::Keyword("else")) {
                return Err(else_error(next.span));
            }
        }
        Ok(Stmt::If(If {
            branches,
            else_branch,
            trivia: Trivia::default(),
            span: start.to(self.last),
        }))
    }

    // -- expressions (section 4.4) ------------------------------------------

    fn assign_in_condition(&self) -> Diagnostic {
        Diagnostic::new(
            Code::E1012,
            self.tok().span,
            "expected `==` in a condition, found `=`",
        )
        .label("`=` changes state; conditions compare")
        .help("replace `=` with `==`")
    }

    fn expr(&mut self) -> PResult<Expr> {
        self.enter()?;
        let result = self.expr_inner();
        self.leave();
        result
    }

    fn expr_inner(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        let base = self.depth;
        let mut node = self.not_expr()?;
        let mut kind: Option<BinaryOp> = None;
        loop {
            let op = if self.at_kw("and") {
                BinaryOp::And
            } else if self.at_kw("or") {
                BinaryOp::Or
            } else {
                break;
            };
            if let Some(first) = kind
                && first != op
            {
                return Err(Diagnostic::new(
                    Code::E1016,
                    self.tok().span,
                    "`and` and `or` mixed without parentheses",
                )
                .label(format!("`{}` after `{}`", op.as_str(), first.as_str()))
                .help("add parentheses: `(a and b) or c`"));
            }
            kind = Some(op);
            // Each operator of a chain makes the AST one level deeper.
            self.enter()?;
            self.advance();
            let right = self.not_expr()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
                span: start.to(self.last),
            };
        }
        self.depth = base;
        if self.at_p(Punct::Assign) {
            return Err(self.assign_in_condition());
        }
        Ok(node)
    }

    fn not_expr(&mut self) -> PResult<Expr> {
        if self.at_kw("not") {
            let start = self.advance().span;
            self.enter()?;
            let operand = self.not_expr();
            self.leave();
            let operand = operand?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(operand),
                span: start.to(self.last),
            });
        }
        self.cmp_expr()
    }

    fn cmp_op(&self) -> Option<BinaryOp> {
        match self.tok().kind {
            Kind::Punct(Punct::EqEq) => Some(BinaryOp::Eq),
            Kind::Punct(Punct::NotEq) => Some(BinaryOp::Ne),
            Kind::Punct(Punct::Lt) => Some(BinaryOp::Lt),
            Kind::Punct(Punct::Le) => Some(BinaryOp::Le),
            Kind::Punct(Punct::Gt) => Some(BinaryOp::Gt),
            Kind::Punct(Punct::Ge) => Some(BinaryOp::Ge),
            _ => None,
        }
    }

    fn cmp_expr(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        let left = self.arith()?;
        let node = if let Some(op) = self.cmp_op() {
            self.advance();
            let right = self.arith()?;
            Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span: start.to(self.last),
            }
        } else if self.at_kw("in") {
            self.advance();
            let min = self.arith()?;
            self.expect_kw("to")?;
            let max = self.arith()?;
            Expr::InRange {
                value: Box::new(left),
                min: Box::new(min),
                max: Box::new(max),
                span: start.to(self.last),
            }
        } else {
            if self.at_p(Punct::Assign) {
                return Err(self.assign_in_condition());
            }
            return Ok(left);
        };
        if self.cmp_op().is_some() || self.at_kw("in") {
            return Err(
                Diagnostic::new(Code::E1017, self.tok().span, "chained comparison")
                    .label("a comparison cannot be compared again")
                    .help("split it with `and`: `a < b and b < c`"),
            );
        }
        if self.at_p(Punct::Assign) {
            return Err(self.assign_in_condition());
        }
        Ok(node)
    }

    fn set_expr(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        let min = self.arith()?;
        if self.at_kw("to") {
            self.advance();
            let max = self.arith()?;
            return Ok(Expr::Range {
                min: Box::new(min),
                max: Box::new(max),
                span: start.to(self.last),
            });
        }
        Ok(min)
    }

    fn arith(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        let base = self.depth;
        let mut node = self.term()?;
        loop {
            let op = match self.tok().kind {
                Kind::Punct(Punct::Plus) => BinaryOp::Add,
                Kind::Punct(Punct::Minus) => BinaryOp::Sub,
                _ => break,
            };
            self.enter()?;
            self.advance();
            let right = self.term()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
                span: start.to(self.last),
            };
        }
        self.depth = base;
        Ok(node)
    }

    fn term(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        let base = self.depth;
        let mut node = self.unary()?;
        loop {
            let op = match self.tok().kind {
                Kind::Punct(Punct::Star) => BinaryOp::Mul,
                Kind::Punct(Punct::Slash) => BinaryOp::Div,
                Kind::Keyword("mod") => BinaryOp::Mod,
                _ => break,
            };
            self.enter()?;
            self.advance();
            let right = self.unary()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
                span: start.to(self.last),
            };
        }
        self.depth = base;
        Ok(node)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        if self.at_p(Punct::Minus) {
            self.advance();
            self.enter()?;
            let operand = self.unary();
            self.leave();
            let operand = operand?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(operand),
                span: start.to(self.last),
            });
        }
        let base = self.depth;
        let mut node = self.primary()?;
        while self.at_p(Punct::Dot) {
            self.enter()?;
            self.advance();
            let (attr, _) = self.ident("a field name")?;
            node = Expr::Attr {
                object: Box::new(node),
                attr,
                span: start.to(self.last),
            };
        }
        self.depth = base;
        Ok(node)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let t = self.tok().clone();
        match &t.kind {
            Kind::Int(value) => {
                self.advance();
                Ok(Expr::Int {
                    value: *value,
                    span: t.span,
                })
            }
            Kind::Str(_) => Err(
                Diagnostic::new(Code::E1036, t.span, "text in an expression")
                    .label("logic uses enums, never text")
                    .help("use an enum value"),
            ),
            Kind::Keyword("true" | "false") => {
                self.advance();
                Ok(Expr::Bool {
                    value: t.text == "true",
                    span: t.span,
                })
            }
            Kind::Keyword("players") => {
                self.advance();
                Ok(Expr::Name {
                    name: "players".to_owned(),
                    span: t.span,
                })
            }
            Kind::Keyword("all") if self.peek_p(1, Punct::LParen) => {
                self.advance();
                self.call_rest("all".to_owned(), t.span)
            }
            Kind::Keyword("roll") => Err(roll_error(t.span)),
            Kind::Keyword(k) if self.peek_p(1, Punct::LParen) || self.peek_p(1, Punct::Dot) => Err(
                Diagnostic::new(Code::E1018, t.span, format!("keyword `{k}` used as a name"))
                    .label("this word is reserved")
                    .help(format!("pick another name, for example `{k}_zone`")),
            ),
            Kind::Ident(name) => {
                self.advance();
                if self.at_p(Punct::LParen) {
                    return self.call_rest(name.clone(), t.span);
                }
                Ok(Expr::Name {
                    name: name.clone(),
                    span: t.span,
                })
            }
            Kind::Punct(Punct::LParen) => {
                self.advance();
                let inner = self.expr()?;
                self.expect_p(Punct::RParen)?;
                Ok(Expr::Paren {
                    expr: Box::new(inner),
                    span: t.span.to(self.last),
                })
            }
            _ => Err(self.unexpected("an expression")),
        }
    }

    /// After the callee: `( args )` or `( body for x in set )`.
    fn call_rest(&mut self, callee: String, start: Span) -> PResult<Expr> {
        self.expect_p(Punct::LParen)?;
        if self.at_p(Punct::RParen) {
            self.advance();
            return Ok(Expr::Call {
                callee,
                args: Vec::new(),
                span: start.to(self.last),
            });
        }
        let first = self.expr()?;
        if self.at_kw("for") {
            self.advance();
            let (var, _) = self.ident("a variable")?;
            self.expect_kw("in")?;
            let over = self.set_expr()?;
            self.expect_p(Punct::RParen)?;
            return Ok(Expr::Comprehension {
                callee,
                body: Box::new(first),
                var,
                over: Box::new(over),
                span: start.to(self.last),
            });
        }
        let mut args = vec![first];
        while self.at_p(Punct::Comma) {
            self.advance();
            if self.at_p(Punct::RParen) {
                break;
            }
            args.push(self.expr()?);
        }
        self.expect_p(Punct::RParen)?;
        Ok(Expr::Call {
            callee,
            args,
            span: start.to(self.last),
        })
    }
}

fn unknown_section(word: &str, span: Span) -> Diagnostic {
    let mut help = format!("use one of: {}", SECTIONS.join(", "));
    if let Some(c) = closest(word, &SECTIONS) {
        help = format!("did you mean `{c}`? {help}");
    }
    Diagnostic::new(Code::E1024, span, format!("unknown section `{word}`")).help(help)
}

fn else_error(span: Span) -> Diagnostic {
    Diagnostic::new(
        Code::E1015,
        span,
        "`else` must be on the same line as the `}` before it",
    )
    .help("put `else` on the line of the `}` before it, as `} else {`")
}

fn elif_error(word: &str, span: Span) -> Diagnostic {
    Diagnostic::new(Code::E1015, span, format!("`{word}` is not a keyword")).help("write `else if`")
}

fn roll_error(span: Span) -> Diagnostic {
    Diagnostic::new(Code::E1033, span, "`roll` inside an expression")
        .label("randomness only in `let x = roll A to B`")
        .help("write `let x = roll A to B` on its own line and use `x`")
}

#[cfg(test)]
mod tests {
    use super::{closest, distance};

    #[test]
    fn edit_distance() {
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(
            closest("visibilty", &["visibility", "ordered"]),
            Some("visibility")
        );
        assert_eq!(closest("colour", &["visibility", "ordered"]), None);
    }
}
