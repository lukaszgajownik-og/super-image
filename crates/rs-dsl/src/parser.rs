//! Recursive-descent parser: the grammar of section 4 of the spec, the
//! restrictions the grammar does not express (sections 3, 4.4, 5.1, 5.2) and
//! the trivia of section 13.1.
//!
//! The parser stops at the first error. It is written by hand rather than
//! with a parser library so that every typical mistake gets its own code,
//! location and help (D-7), and so that comments and blank lines can be kept
//! exactly where section 13.1 puts them.
//!
//! **Stack.** The parser is recursive, so its depth is bounded by
//! [`MAX_DEPTH`] and its frames are kept small, also in debug builds (N-8):
//! errors are boxed and built in `#[cold]` functions outside the recursive
//! path, tokens are never cloned, and every statement kind has its own
//! function.

use std::collections::BTreeMap;

use crate::ast::{
    Action, Amount, Assign, AssignOp, Assume, BinaryOp, Board, CardDecl, Component, Condition,
    CounterDecl, Deal, Edge, EdgeType, ElseBranch, EnumDecl, Event, Expr, Field, For, GameSection,
    Goal, GoalOp, GoalUnit, GoalValue, GraphDecl, GridDecl, If, IfBranch, Invariant, Let, LetRoll,
    Metric, MetricArg, MetricValue, Move, NodeType, Outcome, Param, Players, Program,
    PropertyTrivia, PropertyTriviaMap, Require, Scoring, SectionTrivia, Shuffle, Step, Stmt,
    Target, TokenDecl, Trigger, Trivia, Turn, Type, UnaryOp, Zone, ZoneRef,
};
use crate::diagnostic::{Code, Diagnostic, Hint};
use crate::lexer::{Kind, Punct, Token};
use crate::span::{NodeSpan, Span};

/// Errors are boxed: a `Result` of the size of a pointer keeps the frames
/// of the recursive functions small.
type PResult<T> = Result<T, Box<Diagnostic>>;

/// The items of a property block: key, value and trivia.
type Props = Vec<(&'static str, Prop, Ctx)>;

/// Deepest nesting of blocks and expressions (section 4.4), which bounds the
/// depth of the AST and of its JSON.
///
/// The section block is level 1. Every nested block (`if`, `else if`,
/// `else`, `for`, a declaration body, `require`, `cost`, `effect`, `final`),
/// parenthesis, call or comprehension, unary `-` or `not`, comparison or
/// `in`, and every operator of a chain (`and`, `or`, `+`, `-`, `*`, `/`,
/// `mod`, `.`) adds one.
///
/// The value keeps every reader of an accepted file safe, measured in debug
/// builds for each construct at exactly this depth: the recursive parser
/// with serialisation and reading back needs at most 340 KiB of stack (a
/// third of the 1 MiB main thread of Windows), and the deepest JSON, nested
/// `if`s at 4 levels of JSON each, is 81 levels deep, within the default
/// recursion limit of serde_json (128). Real rules need far fewer: Nim
/// reaches 5, War 6.
pub const MAX_DEPTH: u32 = 20;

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
pub(crate) fn parse_tokens(tokens: Vec<Token>) -> Result<Program, Diagnostic> {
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
    match parser.program() {
        Ok(program) => Ok(program),
        // A construct of US-207 that this parser does not read yet is
        // `E1042`, not a syntax error (US-104).
        Err(d) => Err(crate::unsupported::classify(*d, &parser.toks)),
    }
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
            return Err(err_duplicate_property(key, span));
        }
        let mine = self.index(key);
        if let Some(later) = self.seen.iter().find(|k| self.index(k) > mine) {
            return Err(err_out_of_order(key, later, self.rules, span));
        }
        self.seen.push(key);
        Ok(())
    }

    fn finish(&self, header: Span) -> PResult<()> {
        match self.rules.required.iter().find(|k| !self.seen.contains(k)) {
            Some(key) => Err(err_missing(key, self.rules.owner, header)),
            None => Ok(()),
        }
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
// Diagnostics. Each is built in a cold function that is never inlined, so
// that the recursive functions do not carry their temporaries on the stack.
// ---------------------------------------------------------------------------

fn boxed(d: Diagnostic) -> Box<Diagnostic> {
    Box::new(d)
}

#[cold]
#[inline(never)]
fn doc_error(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1031,
            span,
            "doc comment not followed by a declaration",
        )
        .label("`///` belongs directly above a declaration")
        .help("use `//`, or move the `///` lines directly above a declaration"),
    )
}

#[cold]
#[inline(never)]
fn assume_error(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1029, span, "`@assume` not directly above an item")
            .help("write `@assume A1 \"text\"` directly above the line it is about"),
    )
}

#[cold]
#[inline(never)]
fn err_duplicate_property(key: &str, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1025, span, format!("duplicate property `{key}`"))
            .help(format!("remove one of the two `{key}` lines")),
    )
}

#[cold]
#[inline(never)]
fn err_out_of_order(key: &str, later: &str, rules: &Rules, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1028,
            span,
            format!("`{key}` is out of order in `{}`", rules.owner),
        )
        .help(format!(
            "move `{key}` above `{later}`; the order is {}",
            rules.order.join(", ")
        )),
    )
}

#[cold]
#[inline(never)]
fn err_missing(key: &str, owner: &str, header: Span) -> Box<Diagnostic> {
    let what = if matches!(key, "node" | "step") {
        format!("missing required `{key}` in `{owner}`")
    } else {
        format!("missing required property `{key}` in `{owner}`")
    };
    boxed(Diagnostic::new(Code::E1027, header, what).help(missing_help(key)))
}

#[cold]
#[inline(never)]
fn err_unknown_property(word: &str, rules: &Rules, span: Span) -> Box<Diagnostic> {
    let mut help = format!("`{}` takes: {}", rules.owner, rules.order.join(", "));
    if let Some(c) = closest(word, rules.order) {
        help.push_str(&format!("; did you mean `{c}`?"));
    }
    boxed(
        Diagnostic::new(
            Code::E1026,
            span,
            format!("unknown property `{word}` in `{}`", rules.owner),
        )
        .help(help),
    )
}

#[cold]
#[inline(never)]
fn err_keyword_as_name(word: &str, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1018,
            span,
            format!("keyword `{word}` used as a name"),
        )
        .label("this word is reserved")
        .help(format!("pick another name, for example `{word}_zone`")),
    )
}

#[cold]
#[inline(never)]
fn err_depth(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1038,
            span,
            format!("nesting is deeper than {MAX_DEPTH} levels"),
        )
        .label("the limit of section 4.4 is reached here")
        .help("simplify the nesting"),
    )
}

#[cold]
#[inline(never)]
fn err_more_than_one(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1035, span, "more than one item on a line")
            .label("a new item starts here")
            .help("put each item on its own line"),
    )
}

#[cold]
#[inline(never)]
fn err_rbrace_at_end_of_item(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1010, span, "expected end of line, found `}`")
            .help("put `}` on its own line"),
    )
}

#[cold]
#[inline(never)]
fn err_brace_on_next_line(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1011,
            span,
            "`{` must be on the same line as its header",
        )
        .help("move `{` to the end of the previous line"),
    )
}

#[cold]
#[inline(never)]
fn err_empty_block(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1010, span, "empty block `{}`")
            .label("a block has at least one item, or is written over two lines")
            .help("put `}` on its own line, or remove the empty block"),
    )
}

#[cold]
#[inline(never)]
fn err_unclosed_block(span: Span, open_line: u32) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1010, span, "expected `}`, found end of file")
            .label("the block is not closed")
            .hint(Hint::UnclosedBlock)
            .help(format!(
                "close the block opened at line {open_line} with `}}`"
            )),
    )
}

#[cold]
#[inline(never)]
fn err_one_line_unclosed(tok: &Token) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1010,
            tok.span,
            format!("expected `}}`, found {}", tok.describe()),
        )
        .help("close the block on this line, or put the item on its own line"),
    )
}

#[cold]
#[inline(never)]
fn err_empty_parens(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1034, span, "empty parentheses after an action name")
            .help("remove `()`"),
    )
}

#[cold]
#[inline(never)]
fn err_header_value(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1002, span, "missing DSL version header")
            .help("add `dsl 0` as the first line"),
    )
}

#[cold]
#[inline(never)]
fn err_after_header(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1035, span, "code after `dsl 0`")
            .help("put each item on its own line"),
    )
}

#[cold]
#[inline(never)]
fn err_duplicate_section(name: &str, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1023, span, format!("duplicate section `{name}`"))
            .help(format!("merge the two `{name}` sections into one")),
    )
}

#[cold]
#[inline(never)]
fn err_section_order(name: &str, later: &str, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1022,
            span,
            format!("section `{name}` is out of order"),
        )
        .label(format!("`{name}` comes before `{later}`"))
        .help(format!("move `{name}` above `{later}`")),
    )
}

#[cold]
#[inline(never)]
fn unknown_section(word: &str, span: Span) -> Box<Diagnostic> {
    let mut help = format!("use one of: {}", SECTIONS.join(", "));
    if let Some(c) = closest(word, &SECTIONS) {
        help = format!("did you mean `{c}`? {help}");
    }
    boxed(Diagnostic::new(Code::E1024, span, format!("unknown section `{word}`")).help(help))
}

#[cold]
#[inline(never)]
fn else_error(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1015,
            span,
            "`else` must be on the same line as the `}` before it",
        )
        .help("put `else` on the line of the `}` before it, as `} else {`"),
    )
}

#[cold]
#[inline(never)]
fn elif_error(word: &str, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1015, span, format!("`{word}` is not a keyword"))
            .help("write `else if`"),
    )
}

#[cold]
#[inline(never)]
fn roll_error(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1033, span, "`roll` inside an expression")
            .label("randomness only in `let x = roll A to B`")
            .help("write `let x = roll A to B` on its own line and use `x`"),
    )
}

#[cold]
#[inline(never)]
fn err_assign_in_condition(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1012, span, "expected `==` in a condition, found `=`")
            .label("`=` changes state; conditions compare")
            .help("replace `=` with `==`"),
    )
}

#[cold]
#[inline(never)]
fn err_mixed_and_or(op: BinaryOp, first: BinaryOp, span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(
            Code::E1016,
            span,
            "`and` and `or` mixed without parentheses",
        )
        .label(format!("`{}` after `{}`", op.as_str(), first.as_str()))
        .help("add parentheses: `(a and b) or c`"),
    )
}

#[cold]
#[inline(never)]
fn err_chained(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1017, span, "chained comparison")
            .label("a comparison cannot be compared again")
            .help("split it with `and`: `a < b and b < c`"),
    )
}

#[cold]
#[inline(never)]
fn err_string_in_expr(span: Span) -> Box<Diagnostic> {
    boxed(
        Diagnostic::new(Code::E1036, span, "text in an expression")
            .label("logic uses enums, never text")
            .help("use an enum value"),
    )
}

/// `E1010` (or the more precise code for the token found) at `tok`.
#[cold]
#[inline(never)]
fn err_unexpected(tok: &Token, expected: &str) -> Box<Diagnostic> {
    boxed(match &tok.kind {
        Kind::Percent(_) | Kind::Pp(_) => Diagnostic::new(
            Code::E1021,
            tok.span,
            format!("`{}` outside `goals`", tok.text),
        )
        .label("rules use integers")
        .help("rules use integers, percentages belong in `goals`"),
        Kind::Doc(_) => return doc_error(tok.span),
        Kind::Annotation(_) => return assume_error(tok.span),
        Kind::Nl { .. } | Kind::Eof => Diagnostic::new(
            Code::E1010,
            tok.span,
            format!("expected {expected}, found {}", tok.describe()),
        )
        .help(format!("insert {expected} here")),
        _ => {
            let found = tok.describe();
            Diagnostic::new(
                Code::E1010,
                tok.span,
                format!("expected {expected}, found {found}"),
            )
            .help(format!(
                "insert {expected} before {found}, or remove {found}"
            ))
        }
    })
}

/// What was expected instead of `tok`, where a name belongs.
#[cold]
#[inline(never)]
fn err_not_a_name(tok: &Token, what: &str) -> Box<Diagnostic> {
    match &tok.kind {
        Kind::Keyword(k) => err_keyword_as_name(k, tok.span),
        _ => err_unexpected(tok, what),
    }
}

#[cold]
#[inline(never)]
fn err_expected_punct(tok: &Token, p: Punct) -> Box<Diagnostic> {
    let d = err_unexpected(tok, &format!("`{}`", p.as_str()));
    if d.code != Code::E1010 {
        return d;
    }
    // US-104: one mark was expected; `check` decides whether inserting it
    // is a certain fix.
    let hint = Hint::Expected {
        punct: p.as_str(),
        at_eof: matches!(tok.kind, Kind::Eof),
        at_eol: matches!(tok.kind, Kind::Nl { .. }),
    };
    boxed((*d).hint(hint))
}

#[cold]
#[inline(never)]
fn err_expected_kw(tok: &Token, kw: &str) -> Box<Diagnostic> {
    err_unexpected(tok, &format!("`{kw}`"))
}

#[cold]
#[inline(never)]
fn err_not_a_declaration(
    tok: &Token,
    colon: bool,
    owner: &str,
    keywords: &[&str],
) -> Box<Diagnostic> {
    let list = keywords
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(" or ");
    if let (Kind::Ident(w), true) = (&tok.kind, colon) {
        return boxed(
            Diagnostic::new(
                Code::E1026,
                tok.span,
                format!("unknown property `{w}` in `{owner}`"),
            )
            .help(format!("`{owner}` takes {list} declarations")),
        );
    }
    err_unexpected(tok, &list)
}

#[cold]
#[inline(never)]
fn err_not_a_property(tok: &Token, rules: &Rules) -> Box<Diagnostic> {
    let list = rules
        .order
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    err_unexpected(tok, &format!("one of {list}"))
}

#[cold]
#[inline(never)]
fn err_colon_after(tok: &Token, key: &str) -> Box<Diagnostic> {
    let d = err_unexpected(tok, &format!("`:` after `{key}`"));
    if d.code != Code::E1010 {
        return d;
    }
    // US-104: a property key without its `:`; inserting it is certain.
    let hint = Hint::Expected {
        punct: ":",
        at_eof: matches!(tok.kind, Kind::Eof),
        at_eol: matches!(tok.kind, Kind::Nl { .. }),
    };
    boxed((*d).hint(hint))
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

    /// `true` when the item has no trivia at all: no `property_trivia`
    /// entry would be stored for it.
    fn is_plain(&self) -> bool {
        self.trivia.is_empty() && self.end_comments.as_ref().is_none_or(Vec::is_empty)
    }

    /// The entry for `property_trivia`, or `None` when all empty.
    fn property_trivia(self) -> Option<PropertyTrivia> {
        if self.is_plain() {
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

/// The block an item opened.
struct BlockInfo {
    multiline: bool,
    open_comment: Option<String>,
    end_comments: Vec<String>,
}

/// How a block starts.
enum Opened {
    /// `{ X }` on one line.
    OneLine,
    /// `{` and a line end.
    MultiLine {
        open_line: u32,
        open_comment: Option<String>,
    },
}

/// What follows in a multi-line block.
enum Next {
    /// An item, with its doc comment and trivia.
    Item(Box<Ctx>),
    /// The closing `}` (consumed), with the comments before it.
    End(Vec<String>),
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
    /// Levels of section 4.4 being parsed.
    depth: u32,
}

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

    /// Consumes the current token and returns its span. Its inner comments
    /// go to the item being parsed.
    fn advance(&mut self) -> Span {
        let Some(t) = self.toks.get_mut(self.pos) else {
            return self.eof.span;
        };
        let span = t.span;
        if matches!(t.kind, Kind::Eof) {
            return span;
        }
        let newline = matches!(t.kind, Kind::Nl { .. });
        let inner = core::mem::take(&mut t.inner);
        self.pos = self.pos.saturating_add(1);
        if !inner.is_empty()
            && let Some(frame) = self.frames.last_mut()
        {
            frame.extend(inner);
        }
        if !newline {
            self.last = span;
        }
        span
    }

    /// The span from `start` to the last token consumed.
    fn node_span(&self, start: Span) -> NodeSpan {
        NodeSpan(start.to(self.last))
    }

    fn keyword(&self) -> Option<&'static str> {
        match self.tok().kind {
            Kind::Keyword(k) => Some(k),
            _ => None,
        }
    }

    fn at_kw(&self, kw: &str) -> bool {
        self.keyword() == Some(kw)
    }

    fn at_p(&self, p: Punct) -> bool {
        matches!(self.tok().kind, Kind::Punct(q) if q == p)
    }

    fn peek_p(&self, n: usize, p: Punct) -> bool {
        matches!(self.peek(n).kind, Kind::Punct(q) if q == p)
    }

    fn at_nl(&self) -> bool {
        matches!(self.tok().kind, Kind::Nl { .. })
    }

    fn at_eof(&self) -> bool {
        matches!(self.tok().kind, Kind::Eof)
    }

    fn unexpected(&self, expected: &str) -> Box<Diagnostic> {
        err_unexpected(self.tok(), expected)
    }

    /// One level deeper (section 4.4); `E1038` beyond [`MAX_DEPTH`].
    fn enter(&mut self) -> PResult<()> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > MAX_DEPTH {
            return Err(err_depth(self.tok().span));
        }
        Ok(())
    }

    /// [`Parser::enter`] for one more operator of a chain (`a + b + c`).
    fn enter_chain(&mut self) -> PResult<()> {
        self.enter()
            .map_err(|d| boxed((*d).hint(Hint::OperatorChain)))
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
            Ok(self.advance())
        } else {
            Err(err_expected_punct(self.tok(), p))
        }
    }

    fn expect_kw(&mut self, kw: &str) -> PResult<Span> {
        if self.at_kw(kw) {
            Ok(self.advance())
        } else {
            Err(err_expected_kw(self.tok(), kw))
        }
    }

    /// An identifier; a keyword here is `E1018`.
    fn ident(&mut self, what: &str) -> PResult<(String, Span)> {
        if let Kind::Ident(w) = &self.tok().kind {
            let w = w.clone();
            return Ok((w, self.advance()));
        }
        Err(err_not_a_name(self.tok(), what))
    }

    fn string(&mut self) -> PResult<String> {
        if let Kind::Str(s) = &self.tok().kind {
            let s = s.clone();
            self.advance();
            return Ok(s);
        }
        Err(self.unexpected("a string in double quotes"))
    }

    fn int_lit(&mut self) -> PResult<u64> {
        if let Kind::Int(v) = self.tok().kind {
            self.advance();
            return Ok(u64::try_from(v).unwrap_or(0));
        }
        Err(self.unexpected("an integer"))
    }

    // -- trivia -----------------------------------------------------------

    fn push_inner(&mut self, comment: String) {
        if let Some(frame) = self.frames.last_mut() {
            frame.push(comment);
        }
    }

    /// Moves the inner comments of the item just parsed into its trivia.
    fn pop_frame(&mut self, ctx: &mut Ctx) {
        if let Some(inner) = self.frames.pop() {
            ctx.trivia.comments.extend(inner);
        }
    }

    /// Skips newlines inside a list, keeping their comments as inner ones.
    fn skip_list_newlines(&mut self) {
        while let Kind::Nl { comment } = &self.tok().kind {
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
            let span = self.tok().span;
            match &self.tok().kind {
                Kind::Nl { comment } => {
                    let comment = comment.clone();
                    if let Some(s) = lead.doc_span {
                        return Err(doc_error(s));
                    }
                    if let Some(s) = lead.assume_span {
                        return Err(assume_error(s));
                    }
                    match comment {
                        Some(c) => lead.comments.push(c),
                        None => lead.blank = true,
                    }
                    self.advance();
                }
                Kind::Doc(text) => {
                    let text = text.clone();
                    if lead.assume_span.is_some() {
                        // Doc comment lines come before annotations.
                        return Err(doc_error(span));
                    }
                    lead.docs.push(text);
                    lead.doc_span.get_or_insert(span);
                    self.advance();
                    self.line_after_prefix(span, true)?;
                }
                Kind::Annotation(a) => {
                    let assume = Assume {
                        id: a.id.clone(),
                        text: a.text.clone(),
                        span: NodeSpan(span),
                    };
                    lead.assume.push(assume);
                    lead.assume_span.get_or_insert(span);
                    self.advance();
                    self.line_after_prefix(span, false)?;
                }
                _ => return Ok(lead),
            }
        }
    }

    /// A doc comment or `@assume` line ends with its line.
    fn line_after_prefix(&mut self, span: Span, doc: bool) -> PResult<()> {
        match self.tok().kind {
            Kind::Nl { .. } => {
                self.advance();
                Ok(())
            }
            Kind::Eof => Ok(()),
            _ if doc => Err(doc_error(span)),
            _ => Err(assume_error(span)),
        }
    }

    /// Consumes the end of an item's line and keeps its comment.
    fn end_item(&mut self, ctx: &mut Ctx) -> PResult<()> {
        match &self.tok().kind {
            Kind::Nl { comment } => {
                let comment = comment.clone();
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
            // `}` is not an item: section 3.3.
            Kind::Punct(Punct::RBrace) => Err(err_rbrace_at_end_of_item(self.tok().span)),
            _ => Err(err_more_than_one(self.tok().span)),
        }
    }

    // -- blocks -----------------------------------------------------------

    fn open_brace(&mut self) -> PResult<Span> {
        if self.at_p(Punct::LBrace) {
            return Ok(self.advance());
        }
        if self.at_nl() {
            let mut k = 0usize;
            loop {
                let t = self.peek(k);
                match t.kind {
                    Kind::Nl { .. } => k = k.saturating_add(1),
                    Kind::Punct(Punct::LBrace) => return Err(err_brace_on_next_line(t.span)),
                    _ => break,
                }
            }
        }
        Err(self.unexpected("`{`"))
    }

    /// The `{` of a block, and the line end after it for a multi-line one.
    fn open_block(&mut self) -> PResult<Opened> {
        let open = self.open_brace()?;
        if self.at_p(Punct::RBrace) {
            return Err(err_empty_block(open.to(self.tok().span)));
        }
        if !self.at_nl() && !self.at_eof() {
            return Ok(Opened::OneLine);
        }
        let open_comment = match &self.tok().kind {
            Kind::Nl { comment } => comment.clone(),
            _ => None,
        };
        self.advance();
        Ok(Opened::MultiLine {
            open_line: open.line,
            open_comment,
        })
    }

    /// The `}` of a one-line block.
    fn close_one_line(&mut self) -> PResult<()> {
        if self.at_p(Punct::RBrace) {
            self.advance();
            return Ok(());
        }
        if self.at_nl() || self.at_eof() {
            return Err(err_one_line_unclosed(self.tok()));
        }
        Err(err_more_than_one(self.tok().span))
    }

    /// In a multi-line block: the prefix of the next item, or the closing
    /// `}` with the comments before it.
    fn next_item(&mut self, open_line: u32, first: bool) -> PResult<Next> {
        let lead = self.leading()?;
        if self.at_p(Punct::RBrace) {
            lead.check_end()?;
            self.advance();
            return Ok(Next::End(lead.comments));
        }
        if self.at_eof() {
            lead.check_end()?;
            return Err(err_unclosed_block(self.tok().span, open_line));
        }
        Ok(Next::Item(Box::new(lead.into_ctx(first))))
    }

    /// `block(X)` of section 4.1; one level of section 4.4. `item` parses
    /// one X; it gets the doc comment and trivia collected so far and may
    /// add to them.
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
        let (open_line, open_comment) = match self.open_block()? {
            Opened::OneLine => {
                // One line, exactly one item, no prefix.
                let mut ctx = Ctx::default();
                self.frames.push(Vec::new());
                let value = item(self, &mut ctx);
                self.pop_frame(&mut ctx);
                let value = value?;
                self.close_one_line()?;
                let info = BlockInfo {
                    multiline: false,
                    open_comment: None,
                    end_comments: Vec::new(),
                };
                return Ok((vec![Item { value, ctx }], info));
            }
            Opened::MultiLine {
                open_line,
                open_comment,
            } => (open_line, open_comment),
        };
        let mut items: Vec<Item<T>> = Vec::new();
        loop {
            let mut ctx = match self.next_item(open_line, items.is_empty())? {
                Next::Item(ctx) => *ctx,
                Next::End(end_comments) => {
                    let info = BlockInfo {
                        multiline: true,
                        open_comment,
                        end_comments,
                    };
                    return Ok((items, info));
                }
            };
            self.frames.push(Vec::new());
            let value = item(self, &mut ctx);
            self.pop_frame(&mut ctx);
            let value = value?;
            self.end_item(&mut ctx)?;
            items.push(Item { value, ctx });
        }
    }

    /// The key of a property (`IDENT :`) or the keyword of a sub-block or
    /// declaration allowed by `rules`.
    fn prop_key(&mut self, rules: &'static Rules) -> PResult<(&'static str, Span)> {
        let span = self.tok().span;
        match &self.tok().kind {
            Kind::Ident(w) => {
                let known = rules.order.iter().find(|k| *k == w).copied();
                let colon = self.peek_p(1, Punct::Colon);
                match (known, colon) {
                    (Some(key), true) => {
                        self.advance();
                        self.advance();
                        Ok((key, span))
                    }
                    (Some(key), false) => {
                        self.advance();
                        Err(err_colon_after(self.tok(), key))
                    }
                    (None, _) => Err(err_unknown_property(w, rules, span)),
                }
            }
            Kind::Keyword(k) => match rules.order.iter().find(|x| *x == k).copied() {
                Some(key) => {
                    self.advance();
                    Ok((key, span))
                }
                None => Err(err_unknown_property(k, rules, span)),
            },
            _ => Err(err_not_a_property(self.tok(), rules)),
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
            if !matches!(p.keyword(), Some("node" | "edge" | "step")) {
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

    /// A block of declarations introduced by one of `keywords`, whose block
    /// trivia go to `ctx`.
    fn decl_block<T>(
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
            let colon = p.peek_p(1, Punct::Colon);
            Err(err_not_a_declaration(p.tok(), colon, owner, keywords))
        })?;
        ctx.absorb(&info);
        Ok(items)
    }

    // -- file and sections --------------------------------------------------

    fn program(&mut self) -> PResult<Program> {
        self.frames.push(Vec::new());
        let lead = self.leading()?;
        lead.check_end()?;
        let header_comments = lead.comments;
        self.expect_kw("dsl")?;
        let Kind::Int(version) = self.tok().kind else {
            return Err(err_header_value(self.tok().span));
        };
        self.advance();
        let dsl = u64::try_from(version).unwrap_or(0);
        let header_trailing_comment = match &self.tok().kind {
            Kind::Nl { comment } => {
                let comment = comment.clone();
                self.advance();
                comment
            }
            Kind::Eof => None,
            _ => return Err(err_after_header(self.tok().span)),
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
            let span = self.tok().span;
            let name = match &self.tok().kind {
                Kind::Keyword(k) if SECTIONS.contains(k) => *k,
                Kind::Keyword(w) => return Err(unknown_section(w, span)),
                Kind::Ident(w) => return Err(unknown_section(w, span)),
                _ => return Err(self.unexpected("a section such as `game` or `players`")),
            };
            if seen.contains(&name) {
                return Err(err_duplicate_section(name, span));
            }
            let index = |s: &str| SECTIONS.iter().position(|x| *x == s).unwrap_or(0);
            if let Some(later) = seen.iter().find(|s| index(s) > index(name)) {
                return Err(err_section_order(name, later, span));
            }
            seen.push(name);
            if name != "game"
                && let Some(s) = lead.doc_span
            {
                return Err(doc_error(s));
            }
            // Sections are always separated by one blank line, so
            // `blank_line_before` carries nothing for them (section 13.1).
            let mut ctx = lead.into_ctx(true);
            self.frames.push(Vec::new());
            let result = self.section(name, &mut ctx, &mut program);
            self.pop_frame(&mut ctx);
            result?;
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
        let start = self.advance();
        match name {
            "game" => program.game = Some(self.game_section(start, ctx)?),
            "params" => {
                let items = self.decl_block(ctx, "params", &["param"], |p, _| p.param_decl())?;
                program.params = decorated(items);
            }
            "players" => program.players = Some(self.players_section(start, ctx)?),
            "components" => {
                let items = self.decl_block(
                    ctx,
                    "components",
                    &["enum", "token", "card", "counter"],
                    |p, ictx| p.component_decl(ictx),
                )?;
                program.components = decorated(items);
            }
            "board" => {
                let items = self.decl_block(ctx, "board", &["graph", "grid"], |p, ictx| {
                    p.board_decl(ictx)
                })?;
                program.board = decorated(items);
            }
            "zones" => {
                let items =
                    self.decl_block(ctx, "zones", &["zone"], |p, ictx| p.zone_decl(ictx))?;
                program.zones = decorated(items);
            }
            "setup" => {
                let (body, info) = self.stmt_block()?;
                ctx.absorb(&info);
                program.setup = body;
            }
            "turn" => program.turn = Some(self.turn_section(start, ctx)?),
            "actions" => {
                let items =
                    self.decl_block(ctx, "actions", &["action"], |p, ictx| p.action_decl(ictx))?;
                program.actions = decorated(items);
            }
            "triggers" => {
                let items = self.decl_block(ctx, "triggers", &["trigger"], |p, ictx| {
                    p.trigger_decl(ictx)
                })?;
                program.triggers = decorated(items);
            }
            "end" => {
                let items =
                    self.decl_block(ctx, "end", &["condition"], |p, ictx| p.condition_decl(ictx))?;
                program.end = decorated(items);
            }
            "scoring" => program.scoring = Some(self.scoring_section(start, ctx)?),
            "invariants" => {
                let items =
                    self.decl_block(ctx, "invariants", &["invariant"], |p, _| p.invariant_decl())?;
                program.invariants = decorated(items);
            }
            _ => {
                let items = self.decl_block(ctx, "goals", &["goal"], |p, _| p.goal_decl())?;
                program.goals = decorated(items);
            }
        }
        Ok(())
    }

    fn game_section(&mut self, start: Span, ctx: &mut Ctx) -> PResult<GameSection> {
        let (game_name, name_span) = self.ident("the game's name")?;
        let (items, info) = self.prop_block(&GAME, start.to(name_span), |p, key, _| match key {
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
        Ok(GameSection {
            name: game_name,
            title,
            doc: None,
            assume: Vec::new(),
            property_trivia,
            span: self.node_span(start),
        })
    }

    fn players_section(&mut self, start: Span, ctx: &mut Ctx) -> PResult<Players> {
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
        Ok(Players {
            min,
            max,
            property_trivia,
            span: self.node_span(start),
        })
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
            span: self.node_span(start),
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
            span: self.node_span(start),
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
                span: self.node_span(start),
            });
        }
        self.int_expr()
    }

    fn int_expr(&mut self) -> PResult<Expr> {
        if let Kind::Int(value) = self.tok().kind {
            let span = self.advance();
            return Ok(Expr::Int {
                value,
                span: NodeSpan(span),
            });
        }
        Err(self.unexpected("an integer"))
    }

    fn param_decl(&mut self) -> PResult<Param> {
        let start = self.advance();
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
                span: self.node_span(tstart),
            }
        } else if self.at_kw("bool") {
            self.advance();
            Type::BoolType {
                span: NodeSpan(tstart),
            }
        } else {
            return Err(self.unexpected("`int` or `bool`"));
        };
        self.expect_p(Punct::Assign)?;
        let default = if self.at_kw("true") || self.at_kw("false") {
            let value = self.at_kw("true");
            let span = self.advance();
            Expr::Bool {
                value,
                span: NodeSpan(span),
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
            span: self.node_span(start),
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
                span: self.node_span(start),
            });
        }
        if self.at_kw("bool") {
            self.advance();
            return Ok(Type::BoolType {
                span: NodeSpan(start),
            });
        }
        let (name, span) = self.ident("a type")?;
        Ok(Type::NamedType {
            name,
            span: NodeSpan(span),
        })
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
                span: self.node_span(start),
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
        let start = start.ok_or_else(|| err_missing("start", rules.owner, header))?;
        Ok((copies, start, info.end_comments, property_trivia))
    }

    fn component_decl(&mut self, ctx: &mut Ctx) -> PResult<Component> {
        let kw = self.keyword();
        let start = self.advance();
        match kw {
            Some("enum") => {
                let (name, _, _) = self.decl_head(false)?;
                let values = self.name_list()?;
                Ok(Component::Enum(EnumDecl {
                    name,
                    values,
                    doc: None,
                    trivia: Trivia::default(),
                    span: self.node_span(start),
                }))
            }
            Some("token") => {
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
                    span: self.node_span(start),
                }))
            }
            Some("card") => {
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
                    span: self.node_span(start),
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
                    span: self.node_span(start),
                }))
            }
        }
    }

    fn board_decl(&mut self, ctx: &mut Ctx) -> PResult<Board> {
        let graph = self.at_kw("graph");
        let start = self.advance();
        let (name, _, name_span) = self.decl_head(false)?;
        let header = start.to(name_span);
        if graph {
            return self.graph_decl(name, start, header, ctx);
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
        Ok(Board::Grid(GridDecl {
            name,
            cell,
            width: width.ok_or_else(|| err_missing("width", "grid", header))?,
            height: height.ok_or_else(|| err_missing("height", "grid", header))?,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: self.node_span(start),
        }))
    }

    fn graph_decl(
        &mut self,
        name: String,
        start: Span,
        header: Span,
        ctx: &mut Ctx,
    ) -> PResult<Board> {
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
        Ok(Board::Graph(GraphDecl {
            name,
            nodes,
            edges,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            span: self.node_span(start),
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
            span: self.node_span(start),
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
                span: p.node_span(estart),
            })
        })?;
        ctx.absorb(&info);
        Ok(EdgeType {
            name,
            edges: decorated(items),
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            span: self.node_span(start),
        })
    }

    fn zone_decl(&mut self, ctx: &mut Ctx) -> PResult<Zone> {
        let start = self.advance();
        let (name, per, name_span) = self.decl_head(true)?;
        let (items, info) = self.prop_block(&ZONE, start.to(name_span), |p, key, _| match key {
            "visibility" => Ok(Prop::Name(p.ident("`public`, `owner` or `hidden`")?.0)),
            "ordered" => {
                if p.at_kw("true") || p.at_kw("false") {
                    let value = p.at_kw("true");
                    p.advance();
                    Ok(Prop::Bool(value))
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
            span: self.node_span(start),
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
            span: self.node_span(start),
        })
    }

    fn action_decl(&mut self, ctx: &mut Ctx) -> PResult<Action> {
        let start = self.advance();
        let (name, _, name_span) = self.decl_head(false)?;
        let mut params = Vec::new();
        if self.at_p(Punct::LParen) {
            if self.peek_p(1, Punct::RParen) {
                return Err(err_empty_parens(self.tok().span.to(self.peek(1).span)));
            }
            self.advance();
            params = self.fields()?;
        }
        let (items, info) =
            self.prop_block(&ACTION, start.to(name_span), |p, key, ictx| match key {
                "require" => Ok(Prop::Require(p.require_block(ictx)?)),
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
        // An empty `require` without trivia leaves no trace in the AST, so
        // the block after it is the first item (section 13.1).
        let mut first = false;
        for (key, prop, mut ictx) in items {
            if core::mem::take(&mut first) {
                ictx.trivia.blank_line_before = false;
            }
            match (key, prop) {
                (_, Prop::Require(r)) => {
                    first = r.is_empty() && ictx.is_plain();
                    require = r;
                }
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
            span: self.node_span(start),
        })
    }

    fn require_block(&mut self, ctx: &mut Ctx) -> PResult<Vec<Require>> {
        let (items, info) = self.block(|p, rctx| {
            p.no_doc(rctx)?;
            p.expr()
        })?;
        ctx.absorb(&info);
        Ok(items
            .into_iter()
            .map(|it| Require {
                expr: it.value,
                trivia: it.ctx.trivia,
            })
            .collect())
    }

    fn trigger_decl(&mut self, ctx: &mut Ctx) -> PResult<Trigger> {
        let start = self.advance();
        let (name, per, name_span) = self.decl_head(true)?;
        let header = start.to(name_span);
        let (items, info) = self.prop_block(&TRIGGER, header, |p, key, ictx| match key {
            "on" => Ok(Prop::Event(p.event()?)),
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
        Ok(Trigger {
            name,
            per,
            on: on.ok_or_else(|| err_missing("on", "trigger", header))?,
            when,
            effect: effect.ok_or_else(|| err_missing("effect", "trigger", header))?,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: self.node_span(start),
        })
    }

    fn event(&mut self) -> PResult<Event> {
        let start = self.tok().span;
        let (event, _) = self.ident("an event such as `emptied`")?;
        self.expect_p(Punct::LParen)?;
        let zone = self.zone_ref()?;
        self.expect_p(Punct::RParen)?;
        Ok(Event {
            event,
            zone,
            span: self.node_span(start),
        })
    }

    fn condition_decl(&mut self, ctx: &mut Ctx) -> PResult<Condition> {
        let start = self.advance();
        let (name, per, name_span) = self.decl_head(true)?;
        let header = start.to(name_span);
        let (items, info) = self.prop_block(&CONDITION, header, |p, key, _| match key {
            "when" => Ok(Prop::Expr(p.expr()?)),
            "outcome" => Ok(Prop::Outcome(p.outcome()?)),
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
        Ok(Condition {
            name,
            per,
            when: when.ok_or_else(|| err_missing("when", "condition", header))?,
            outcome: outcome.ok_or_else(|| err_missing("outcome", "condition", header))?,
            doc: None,
            trivia: Trivia::default(),
            end_comments: info.end_comments,
            property_trivia,
            span: self.node_span(start),
        })
    }

    fn outcome(&mut self) -> PResult<Outcome> {
        let start = self.tok().span;
        let (kind, _) = self.ident("`win`, `lose`, `draw` or `by_score`")?;
        let player = if self.at_p(Punct::LParen) {
            self.advance();
            let e = self.expr()?;
            self.expect_p(Punct::RParen)?;
            Some(e)
        } else {
            None
        };
        Ok(Outcome {
            kind,
            player,
            span: self.node_span(start),
        })
    }

    fn invariant_decl(&mut self) -> PResult<Invariant> {
        let start = self.advance();
        let (name, _) = self.ident("the invariant's name")?;
        self.expect_p(Punct::Colon)?;
        let expr = self.expr()?;
        Ok(Invariant {
            name,
            expr,
            doc: None,
            trivia: Trivia::default(),
            span: self.node_span(start),
        })
    }

    // -- goals (section 4.5) ------------------------------------------------

    fn goal_decl(&mut self) -> PResult<Goal> {
        let start = self.advance();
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
            span: self.node_span(mstart),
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
                Kind::Punct(Punct::Assign) => {
                    return Err(err_assign_in_condition(self.tok().span));
                }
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
            span: self.node_span(start),
        })
    }

    fn metric_arg(&mut self) -> PResult<MetricArg> {
        let start = self.tok().span;
        if let Kind::Ident(name) = &self.tok().kind {
            let name = name.clone();
            self.advance();
            if !self.at_p(Punct::Colon) {
                return Ok(MetricArg {
                    name: None,
                    value: Some(MetricValue::Name(name)),
                    span: NodeSpan(start),
                });
            }
            self.advance();
            let value = if let Kind::Ident(v) = &self.tok().kind {
                let v = v.clone();
                self.advance();
                MetricValue::Name(v)
            } else {
                MetricValue::Value(self.goal_value()?)
            };
            return Ok(MetricArg {
                name: Some(name),
                value: Some(value),
                span: self.node_span(start),
            });
        }
        let value = self.goal_value()?;
        Ok(MetricArg {
            name: None,
            value: Some(MetricValue::Value(value)),
            span: self.node_span(start),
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
            span: self.node_span(start),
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
            span: self.node_span(start),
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
            Kind::Keyword(k) if assignment_follows => Err(err_keyword_as_name(k, start)),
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
            span: self.node_span(start),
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
            span: self.node_span(start),
        }))
    }

    fn shuffle_stmt(&mut self, start: Span) -> PResult<Stmt> {
        self.advance();
        let zone = self.zone_ref()?;
        Ok(Stmt::Shuffle(Shuffle {
            zone,
            trivia: Trivia::default(),
            span: self.node_span(start),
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
                span: self.node_span(start),
            }));
        }
        let value = self.expr()?;
        Ok(Stmt::Let(Let {
            name,
            value,
            trivia: Trivia::default(),
            span: self.node_span(start),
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
            span: self.node_span(start),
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
            span: self.node_span(start),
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
            span: self.node_span(start),
        }))
    }

    fn if_stmt(&mut self, ctx: &mut Ctx) -> PResult<Stmt> {
        let start = self.advance();
        let first = self.if_branch(start)?;
        let (first, info) = first;
        ctx.absorb(&info);
        let mut branches = vec![first];
        let mut else_branch = None;
        while self.at_kw("else") {
            let bstart = self.advance();
            if self.at_kw("if") {
                self.advance();
                let (branch, info) = self.if_branch(bstart)?;
                ctx.absorb_more(&info);
                branches.push(branch);
                continue;
            }
            let (body, info) = self.stmt_block()?;
            ctx.absorb_more(&info);
            else_branch = Some(ElseBranch {
                body,
                end_comments: info.end_comments,
                span: self.node_span(bstart),
            });
            break;
        }
        self.check_after_if()?;
        Ok(Stmt::If(If {
            branches,
            else_branch,
            trivia: Trivia::default(),
            span: self.node_span(start),
        }))
    }

    /// The condition and block of `if` or `else if`.
    fn if_branch(&mut self, start: Span) -> PResult<(IfBranch, BlockInfo)> {
        let cond = self.expr()?;
        let (body, info) = self.stmt_block()?;
        let end_comments = info.end_comments.clone();
        Ok((
            IfBranch {
                cond,
                body,
                end_comments,
                span: self.node_span(start),
            },
            info,
        ))
    }

    /// `elif` after an `if`, or `else` on the next line: `E1015`.
    fn check_after_if(&self) -> PResult<()> {
        if let Kind::Ident(w) = &self.tok().kind
            && matches!(w.as_str(), "elif" | "elsif" | "elseif")
        {
            return Err(boxed(
                (*elif_error(w, self.tok().span)).hint(Hint::ElifAfterBrace),
            ));
        }
        if self.at_nl() {
            let mut k = 0usize;
            while matches!(self.peek(k).kind, Kind::Nl { .. }) {
                k = k.saturating_add(1);
            }
            let next = self.peek(k);
            if matches!(next.kind, Kind::Keyword("else")) {
                return Err(boxed((*else_error(next.span)).hint(Hint::ElseOnNewLine)));
            }
        }
        Ok(())
    }

    // -- expressions (section 4.4) ------------------------------------------

    /// An expression. Its own nesting counts levels, the expression itself
    /// does not (section 4.4).
    fn expr(&mut self) -> PResult<Expr> {
        let start = self.tok().span;
        let base = self.depth;
        let mut node = self.not_expr()?;
        let mut kind: Option<BinaryOp> = None;
        loop {
            let op = match self.keyword() {
                Some("and") => BinaryOp::And,
                Some("or") => BinaryOp::Or,
                _ => break,
            };
            if let Some(first) = kind
                && first != op
            {
                return Err(err_mixed_and_or(op, first, self.tok().span));
            }
            kind = Some(op);
            // Each operator of a chain makes the AST one level deeper.
            self.enter_chain()?;
            self.advance();
            let right = self.not_expr()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
                span: self.node_span(start),
            };
        }
        self.depth = base;
        if self.at_p(Punct::Assign) {
            return Err(err_assign_in_condition(self.tok().span));
        }
        Ok(node)
    }

    fn not_expr(&mut self) -> PResult<Expr> {
        if self.at_kw("not") {
            let start = self.advance();
            self.enter()?;
            let operand = self.not_expr();
            self.leave();
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(operand?),
                span: self.node_span(start),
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
            self.enter()?;
            self.advance();
            let right = self.arith();
            self.leave();
            Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right?),
                span: self.node_span(start),
            }
        } else if self.at_kw("in") {
            self.enter()?;
            let range = self.in_range(left, start);
            self.leave();
            range?
        } else {
            if self.at_p(Punct::Assign) {
                return Err(err_assign_in_condition(self.tok().span));
            }
            return Ok(left);
        };
        if self.cmp_op().is_some() || self.at_kw("in") {
            return Err(err_chained(self.tok().span));
        }
        if self.at_p(Punct::Assign) {
            return Err(err_assign_in_condition(self.tok().span));
        }
        Ok(node)
    }

    /// `in min to max` after the tested value.
    fn in_range(&mut self, value: Expr, start: Span) -> PResult<Expr> {
        self.advance();
        let min = self.arith()?;
        self.expect_kw("to")?;
        let max = self.arith()?;
        Ok(Expr::InRange {
            value: Box::new(value),
            min: Box::new(min),
            max: Box::new(max),
            span: self.node_span(start),
        })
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
                span: self.node_span(start),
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
            self.enter_chain()?;
            self.advance();
            let right = self.term()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
                span: self.node_span(start),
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
            self.enter_chain()?;
            self.advance();
            let right = self.unary()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(right),
                span: self.node_span(start),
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
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(operand?),
                span: self.node_span(start),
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
                span: self.node_span(start),
            };
        }
        self.depth = base;
        Ok(node)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let span = self.tok().span;
        match &self.tok().kind {
            Kind::Int(value) => {
                let value = *value;
                self.advance();
                Ok(Expr::Int {
                    value,
                    span: NodeSpan(span),
                })
            }
            Kind::Str(_) => Err(err_string_in_expr(span)),
            Kind::Keyword(k @ ("true" | "false")) => {
                let value = *k == "true";
                self.advance();
                Ok(Expr::Bool {
                    value,
                    span: NodeSpan(span),
                })
            }
            Kind::Keyword("players") => {
                self.advance();
                Ok(Expr::Name {
                    name: "players".to_owned(),
                    span: NodeSpan(span),
                })
            }
            Kind::Keyword("all") if self.peek_p(1, Punct::LParen) => {
                self.advance();
                self.call("all".to_owned(), span)
            }
            Kind::Keyword("roll") => Err(roll_error(span)),
            Kind::Keyword(k) if self.peek_p(1, Punct::LParen) || self.peek_p(1, Punct::Dot) => {
                Err(err_keyword_as_name(k, span))
            }
            Kind::Ident(name) => {
                let name = name.clone();
                self.advance();
                if self.at_p(Punct::LParen) {
                    return self.call(name, span);
                }
                Ok(Expr::Name {
                    name,
                    span: NodeSpan(span),
                })
            }
            Kind::Punct(Punct::LParen) => self.paren(span),
            _ => Err(self.unexpected("an expression")),
        }
    }

    /// `( expr )`: one level.
    fn paren(&mut self, start: Span) -> PResult<Expr> {
        self.advance();
        self.enter()?;
        let inner = self.expr();
        self.leave();
        let inner = inner?;
        self.expect_p(Punct::RParen)?;
        Ok(Expr::Paren {
            expr: Box::new(inner),
            span: self.node_span(start),
        })
    }

    /// After the callee: `( args )` or `( body for x in set )`; one level.
    fn call(&mut self, callee: String, start: Span) -> PResult<Expr> {
        self.enter()?;
        let result = self.call_rest(callee, start);
        self.leave();
        result
    }

    fn call_rest(&mut self, callee: String, start: Span) -> PResult<Expr> {
        self.expect_p(Punct::LParen)?;
        if self.at_p(Punct::RParen) {
            self.advance();
            return Ok(Expr::Call {
                callee,
                args: Vec::new(),
                span: self.node_span(start),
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
                span: self.node_span(start),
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
            span: self.node_span(start),
        })
    }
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
