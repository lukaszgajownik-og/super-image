//! Lexer: sections 3.1 - 3.9 of the spec.
//!
//! The source is read line by line. Every line end becomes an [`Kind::Nl`]
//! token that carries the `//` comment of its line, except where section
//! 3.3 ignores the newline (inside parentheses and directly after a comma);
//! the comments of such lines are *inner* comments and travel with the next
//! token, so the parser can add them to the item that contains them
//! (section 13.1). Doc comment lines and `@assume` lines are one token each.

use crate::diagnostic::{Code, Diagnostic};
use crate::span::Span;

/// Longest identifier (section 3.6).
pub(crate) const MAX_NAME: usize = 64;

/// Largest integer literal, 2^53 - 1 (section 3.8).
pub(crate) const MAX_LITERAL: u64 = 9_007_199_254_740_991;

/// Keywords of section 3.7, reserved by the grammar. `procedures`, `table`,
/// `faces`, `procedure` and `do` are reserved for the constructs of US-207,
/// which the parser reads from US-208 on.
pub(crate) const KEYWORDS: [&str; 64] = [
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
];

/// Punctuation of section 3.9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Punct {
    LBrace,
    RBrace,
    LParen,
    RParen,
    Comma,
    Colon,
    Dot,
    Assign,
    PlusAssign,
    MinusAssign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    At,
}

impl Punct {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Punct::LBrace => "{",
            Punct::RBrace => "}",
            Punct::LParen => "(",
            Punct::RParen => ")",
            Punct::Comma => ",",
            Punct::Colon => ":",
            Punct::Dot => ".",
            Punct::Assign => "=",
            Punct::PlusAssign => "+=",
            Punct::MinusAssign => "-=",
            Punct::EqEq => "==",
            Punct::NotEq => "!=",
            Punct::Lt => "<",
            Punct::Le => "<=",
            Punct::Gt => ">",
            Punct::Ge => ">=",
            Punct::Plus => "+",
            Punct::Minus => "-",
            Punct::Star => "*",
            Punct::Slash => "/",
            Punct::At => "@",
        }
    }
}

/// One `@assume` line (section 3.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Annotation {
    pub(crate) id: String,
    pub(crate) text: String,
}

/// What a token is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// An identifier that is not a keyword.
    Ident(String),
    /// A keyword of section 3.7.
    Keyword(&'static str),
    /// An integer literal, at most 2^53 - 1.
    Int(i64),
    /// A string literal, unescaped.
    Str(String),
    /// `55%`.
    Percent(i64),
    /// `3pp`.
    Pp(i64),
    /// One `///` line, the text after `/// ` (or `///`).
    Doc(String),
    /// One `@assume` line.
    Annotation(Annotation),
    /// Punctuation.
    Punct(Punct),
    /// A line end. `comment` is the text after `//` on that line.
    Nl { comment: Option<String> },
    /// End of file.
    Eof,
}

/// A token with its location and source text.
#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) span: Span,
    pub(crate) text: String,
    /// `//` comments of earlier lines whose newline was ignored.
    pub(crate) inner: Vec<String>,
}

impl Token {
    /// How the token is named in "expected ..., found ..." messages.
    pub(crate) fn describe(&self) -> String {
        match &self.kind {
            Kind::Nl { .. } => "end of line".to_owned(),
            Kind::Eof => "end of file".to_owned(),
            Kind::Str(_) => "a string".to_owned(),
            Kind::Doc(_) => "a doc comment".to_owned(),
            Kind::Annotation(_) => "`@assume`".to_owned(),
            _ => format!("`{}`", self.text),
        }
    }
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Decodes bytes as UTF-8 (`E1003` with the position of the first invalid
/// byte otherwise).
pub(crate) fn decode(bytes: &[u8]) -> Result<&str, Diagnostic> {
    match core::str::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(e) => {
            let valid = bytes
                .get(..e.valid_up_to())
                .and_then(|b| core::str::from_utf8(b).ok())
                .unwrap_or("");
            let valid = valid.strip_prefix('\u{feff}').unwrap_or(valid);
            let line = u32_of(valid.matches('\n').count()).saturating_add(1);
            let last = valid.rsplit('\n').next().unwrap_or("");
            let column = u32_of(last.chars().count()).saturating_add(1);
            Err(Diagnostic::new(
                Code::E1003,
                Span::new(line, column, line, column.saturating_add(1)),
                "invalid UTF-8",
            )
            .label("this byte is not UTF-8")
            .help("save the file as UTF-8"))
        }
    }
}

/// Section 3.1: drops a byte order mark and reads CRLF as LF.
pub(crate) fn normalize(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.replace("\r\n", "\n")
}

fn is_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// A character that can continue a word: ASCII letters, digits, `_`, and
/// non-ASCII letters (rejected later with `E1019`).
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || (!c.is_ascii() && c.is_alphabetic())
}

/// The text of a comment or doc comment line without a final `\r`
/// (sections 3.1 and 13.1): CRLF is a line end, so a `\r` before it, as in
/// a line that ends `\r\r\n`, is not part of the text.
fn comment_text(text: &str) -> &str {
    text.trim_end_matches('\r')
}

/// A `///` doc comment line: exactly three slashes (section 3.4).
fn is_doc_line(stripped: &str) -> bool {
    stripped.starts_with("///") && !stripped.starts_with("////")
}

/// Section 3.2: the first line that is not blank and not a `//` comment must
/// be `dsl 0`. Returns `E1001`, `E1002`, `E1031` or `E1035`.
pub(crate) fn check_header(text: &str) -> Result<(), Diagnostic> {
    for (index, line) in text.split('\n').enumerate() {
        let number = u32_of(index).saturating_add(1);
        let stripped = line.trim_start_matches(is_space);
        let indent = u32_of(
            line.chars()
                .count()
                .saturating_sub(stripped.chars().count()),
        );
        let first = indent.saturating_add(1);
        if stripped.is_empty() {
            continue;
        }
        if is_doc_line(stripped) {
            let end = first.saturating_add(u32_of(stripped.chars().count()));
            return Err(Diagnostic::new(
                Code::E1031,
                Span::new(number, first, number, end),
                "doc comment before the `dsl 0` header",
            )
            .help("use `//`, or move the `///` lines directly above a declaration"));
        }
        if stripped.starts_with("//") {
            continue;
        }
        let code = stripped.split("//").next().unwrap_or("");
        let code = code.trim_end_matches(is_space);
        let missing = || {
            let end = first.saturating_add(u32_of(code.chars().count()));
            Diagnostic::new(
                Code::E1002,
                Span::new(number, first, number, end),
                "missing DSL version header",
            )
            .label("the file must start with `dsl 0`")
            .help("add `dsl 0` as the first line")
        };
        let Some(rest) = code.strip_prefix("dsl") else {
            return Err(missing());
        };
        let value_part = rest.trim_start_matches(is_space);
        if value_part.len() == rest.len() || value_part.is_empty() {
            // `dslx`, `dsl` alone.
            return Err(missing());
        }
        let value: String = value_part.chars().take_while(|c| !is_space(*c)).collect();
        let value_col = first.saturating_add(3).saturating_add(u32_of(
            rest.chars()
                .count()
                .saturating_sub(value_part.chars().count()),
        ));
        let value_end = value_col.saturating_add(u32_of(value.chars().count()));
        if value != "0" {
            return Err(Diagnostic::new(
                Code::E1001,
                Span::new(number, value_col, number, value_end),
                format!("unsupported DSL version `{value}`"),
            )
            .label("this rulesmith reads DSL version 0")
            .help("change the header to `dsl 0` or upgrade rulesmith"));
        }
        let after = value_part.get(value.len()..).unwrap_or("");
        let trailing = after.trim_start_matches(is_space);
        if !trailing.is_empty() {
            let col = value_end.saturating_add(u32_of(
                after
                    .chars()
                    .count()
                    .saturating_sub(trailing.chars().count()),
            ));
            let end = col.saturating_add(u32_of(trailing.chars().count()));
            return Err(Diagnostic::new(
                Code::E1035,
                Span::new(number, col, number, end),
                "code after `dsl 0`",
            )
            .label("only a `//` comment may follow the header")
            .help("put each item on its own line"));
        }
        return Ok(());
    }
    Err(
        Diagnostic::new(Code::E1002, Span::point(1, 1), "missing DSL version header")
            .label("the file must start with `dsl 0`")
            .help("add `dsl 0` as the first line"),
    )
}

/// Reads one line with a column counter.
struct Cursor<'a> {
    rest: &'a str,
    line: u32,
    col: u32,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.rest.chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next()?;
        self.rest = chars.as_str();
        self.col = self.col.saturating_add(1);
        Some(c)
    }

    fn bump_n(&mut self, n: usize) {
        for _ in 0..n {
            self.bump();
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        self.rest.starts_with(s)
    }

    fn span_from(&self, col: u32) -> Span {
        Span::new(self.line, col, self.line, self.col)
    }

    fn span_len(&self, len: usize) -> Span {
        Span::new(
            self.line,
            self.col,
            self.line,
            self.col.saturating_add(u32_of(len)),
        )
    }

    /// Takes characters while `f` holds.
    fn take_while(&mut self, f: impl Fn(char) -> bool) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if !f(c) {
                break;
            }
            out.push(c);
            self.bump();
        }
        out
    }
}

/// The lexer's output for a whole file.
struct Lexer {
    tokens: Vec<Token>,
    /// Open parentheses.
    depth: u32,
    /// Inner comments waiting for the next token.
    pending: Vec<String>,
}

impl Lexer {
    fn push(&mut self, kind: Kind, span: Span, text: String) {
        match kind {
            Kind::Punct(Punct::LParen) => self.depth = self.depth.saturating_add(1),
            Kind::Punct(Punct::RParen) => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
        let inner = core::mem::take(&mut self.pending);
        self.tokens.push(Token {
            kind,
            span,
            text,
            inner,
        });
    }

    fn last_is_comma(&self) -> bool {
        matches!(
            self.tokens.last().map(|t| &t.kind),
            Some(Kind::Punct(Punct::Comma))
        )
    }
}

/// Splits normalised source text (see [`normalize`]) into tokens. The last
/// token is always [`Kind::Eof`].
pub(crate) fn lex(text: &str) -> Result<Vec<Token>, Diagnostic> {
    let mut lx = Lexer {
        tokens: Vec::new(),
        depth: 0,
        pending: Vec::new(),
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let count = lines.len();
    for (index, line) in lines.iter().enumerate() {
        let number = u32_of(index).saturating_add(1);
        let is_last = index.saturating_add(1) == count;
        let comment = lex_line(&mut lx, line, number)?;
        let end = u32_of(line.chars().count()).saturating_add(1);
        if lx.depth > 0 || lx.last_is_comma() {
            if let Some(c) = comment {
                lx.pending.push(c);
            }
        } else if !is_last || !line.is_empty() {
            // A last line without a final newline ends like any other line,
            // so `x` and `x` + "\n" give the same tokens.
            lx.push(
                Kind::Nl { comment },
                Span::point(number, end),
                String::new(),
            );
        }
        if is_last {
            lx.push(Kind::Eof, Span::point(number, end), String::new());
        }
    }
    Ok(lx.tokens)
}

/// Lexes one line; returns the text of its `//` comment.
fn lex_line(lx: &mut Lexer, line: &str, number: u32) -> Result<Option<String>, Diagnostic> {
    let stripped = line.trim_start_matches(is_space);
    let indent = u32_of(
        line.chars()
            .count()
            .saturating_sub(stripped.chars().count()),
    );
    let mut cur = Cursor {
        rest: stripped,
        line: number,
        col: indent.saturating_add(1),
    };
    if is_doc_line(stripped) {
        let body = stripped.get(3..).unwrap_or("");
        let body = body.strip_prefix(' ').unwrap_or(body);
        let body = comment_text(body);
        let span = Span::new(
            number,
            cur.col,
            number,
            cur.col.saturating_add(u32_of(stripped.chars().count())),
        );
        lx.push(Kind::Doc(body.to_owned()), span, stripped.to_owned());
        return Ok(None);
    }
    if stripped.starts_with('@') {
        let annotation = lex_annotation(&mut cur)?;
        let span = Span::new(
            number,
            indent.saturating_add(1),
            number,
            indent
                .saturating_add(1)
                .saturating_add(u32_of(stripped.trim_end_matches(is_space).chars().count())),
        );
        lx.push(
            Kind::Annotation(annotation),
            span,
            stripped.trim_end_matches(is_space).to_owned(),
        );
        return Ok(None);
    }
    while let Some(c) = cur.peek() {
        if is_space(c) {
            cur.bump();
            continue;
        }
        let col = cur.col;
        if is_doc_line(cur.rest) {
            // Section 3.4: a doc comment stands on its own line.
            return Err(Diagnostic::new(
                Code::E1031,
                cur.span_len(cur.rest.chars().count()),
                "doc comment after code",
            )
            .label("`///` starts a doc comment only on its own line")
            .help("use `//` for a comment after code"));
        }
        if cur.starts_with("//") {
            let text = comment_text(cur.rest.get(2..).unwrap_or("")).to_owned();
            return Ok(Some(text));
        }
        if cur.starts_with("/*") {
            return Err(Diagnostic::new(
                Code::E1032,
                cur.span_len(2),
                "block comments are not supported",
            )
            .help("use `//` on each line"));
        }
        if cur.starts_with("..") {
            return Err(range_error(&cur, None));
        }
        if c.is_ascii_digit() {
            let (kind, text) = lex_number(&mut cur)?;
            let span = cur.span_from(col);
            lx.push(kind, span, text);
            continue;
        }
        if is_word_char(c) {
            let word = cur.take_while(is_word_char);
            let span = cur.span_from(col);
            let kind = classify_word(&word, span)?;
            lx.push(kind, span, word);
            continue;
        }
        if c == '"' {
            let start = cur.col;
            let value = lex_string(&mut cur)?;
            let span = cur.span_from(start);
            lx.push(Kind::Str(value), span, "\"...\"".to_owned());
            continue;
        }
        let (kind, len) = lex_punct(&cur)?;
        let span = cur.span_len(len);
        cur.bump_n(len);
        lx.push(Kind::Punct(kind), span, kind.as_str().to_owned());
    }
    Ok(None)
}

/// `E1020` at the `..` under the cursor. `before` is the integer written
/// directly before it, for a help with the numbers filled in.
fn range_error(cur: &Cursor<'_>, before: Option<&str>) -> Diagnostic {
    let inclusive = cur.starts_with("..=");
    let len = if inclusive { 3 } else { 2 };
    let after: String = cur
        .rest
        .get(len..)
        .unwrap_or("")
        .trim_start_matches(is_space)
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .collect();
    let help = match (before, after.is_empty()) {
        (Some(a), false) => format!("write `{a} to {after}`"),
        _ => "write `A to B`".to_owned(),
    };
    Diagnostic::new(
        Code::E1020,
        cur.span_len(len),
        "`..` is not a range in rulesmith",
    )
    .label("ranges are written with `to` and include both ends")
    .help(help)
}

fn lex_punct(cur: &Cursor<'_>) -> Result<(Punct, usize), Diagnostic> {
    let c = cur.peek().unwrap_or(' ');
    let next = cur.peek_at(1);
    let two = |p: Punct| Ok((p, 2));
    let one = |p: Punct| Ok((p, 1));
    match (c, next) {
        ('&', Some('&')) => Err(op_error(cur, "&&", "and")),
        ('|', Some('|')) => Err(op_error(cur, "||", "or")),
        ('!', Some('=')) => two(Punct::NotEq),
        ('!', _) => Err(op_error(cur, "!", "not")),
        ('%', _) => Err(Diagnostic::new(
            Code::E1021,
            cur.span_len(1),
            "`%` is not the remainder operator",
        )
        .help("use `mod` for the remainder")),
        (';', _) => Err(
            Diagnostic::new(Code::E1014, cur.span_len(1), "`;` is not used")
                .help("remove the `;`, a new line ends the item"),
        ),
        ('+', Some('=')) => two(Punct::PlusAssign),
        ('-', Some('=')) => two(Punct::MinusAssign),
        ('=', Some('=')) => two(Punct::EqEq),
        ('<', Some('=')) => two(Punct::Le),
        ('>', Some('=')) => two(Punct::Ge),
        ('{', _) => one(Punct::LBrace),
        ('}', _) => one(Punct::RBrace),
        ('(', _) => one(Punct::LParen),
        (')', _) => one(Punct::RParen),
        (',', _) => one(Punct::Comma),
        (':', _) => one(Punct::Colon),
        ('.', _) => one(Punct::Dot),
        ('=', _) => one(Punct::Assign),
        ('<', _) => one(Punct::Lt),
        ('>', _) => one(Punct::Gt),
        ('+', _) => one(Punct::Plus),
        ('-', _) => one(Punct::Minus),
        ('*', _) => one(Punct::Star),
        ('/', _) => one(Punct::Slash),
        ('@', _) => one(Punct::At),
        _ => Err(Diagnostic::new(
            Code::E1003,
            cur.span_len(1),
            format!("unexpected character `{}`", c.escape_debug()),
        )
        .help("remove the character")),
    }
}

fn op_error(cur: &Cursor<'_>, op: &str, word: &str) -> Diagnostic {
    Diagnostic::new(
        Code::E1013,
        cur.span_len(op.chars().count()),
        format!("`{op}` is not an operator in rulesmith"),
    )
    .help(format!("use `{word}`"))
}

/// Section 3.8: integer, percent and percentage-point literals; fractions,
/// ranges with `..` and malformed numbers are errors.
fn lex_number(cur: &mut Cursor<'_>) -> Result<(Kind, String), Diagnostic> {
    let start = cur.col;
    let digits = cur.take_while(|c| c.is_ascii_digit() || c == '_');
    if cur.peek() == Some('%') {
        let value = int_value(&digits, cur.span_from(start))?;
        cur.bump();
        let text = format!("{digits}%");
        let span = cur.span_from(start);
        return Ok((Kind::Percent(checked_i64(value, span)?), text));
    }
    if cur.starts_with("pp") && !cur.peek_at(2).is_some_and(is_word_char) {
        let value = int_value(&digits, cur.span_from(start))?;
        cur.bump_n(2);
        let text = format!("{digits}pp");
        let span = cur.span_from(start);
        return Ok((Kind::Pp(checked_i64(value, span)?), text));
    }
    if cur.starts_with("..") {
        return Err(range_error(cur, Some(&digits)));
    }
    // The longest run of digits, letters, `_`, and `.` followed by a digit.
    let mut run = digits.clone();
    loop {
        match cur.peek() {
            Some(c) if is_word_char(c) => {
                run.push(c);
                cur.bump();
            }
            Some('.') if cur.peek_at(1).is_some_and(|d| d.is_ascii_digit()) => {
                run.push('.');
                cur.bump();
            }
            _ => break,
        }
    }
    let span = cur.span_from(start);
    if run == digits {
        let value = int_value(&digits, span)?;
        return Ok((Kind::Int(checked_i64(value, span)?), digits));
    }
    if is_fraction(&run) || !run.chars().any(char::is_alphabetic) {
        return Err(Diagnostic::new(
            Code::E1008,
            span,
            format!("`{run}` is a fraction or exponent"),
        )
        .label("rules use integers only")
        .help("rules use integers only: scale the value, for example points times 10"));
    }
    Err(invalid_int(&run, span))
}

/// `digits(.digits)?([eE]digits)?` with at least one of the optional parts.
fn is_fraction(run: &str) -> bool {
    let mut chars = run.chars().peekable();
    let mut seen_digit = false;
    while chars
        .peek()
        .is_some_and(|c| c.is_ascii_digit() || *c == '_')
    {
        seen_digit = true;
        chars.next();
    }
    if !seen_digit {
        return false;
    }
    let mut fraction = false;
    if chars.peek() == Some(&'.') {
        chars.next();
        let mut n = 0;
        while chars
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || *c == '_')
        {
            n = 1;
            chars.next();
        }
        if n == 0 {
            return false;
        }
        fraction = true;
    }
    if chars.peek().is_some_and(|c| *c == 'e' || *c == 'E') {
        chars.next();
        let mut n = 0;
        while chars
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || *c == '_')
        {
            n = 1;
            chars.next();
        }
        if n == 0 {
            return false;
        }
        fraction = true;
    }
    fraction && chars.next().is_none()
}

fn invalid_int(text: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Code::E1006,
        span,
        format!("invalid integer literal `{text}`"),
    )
    .help("write a plain integer such as `10` or `10_000`")
}

/// The value of a run of digits and `_` (section 3.8).
fn int_value(digits: &str, span: Span) -> Result<u64, Diagnostic> {
    if digits.ends_with('_') || digits.contains("__") || digits.starts_with('_') {
        return Err(invalid_int(digits, span));
    }
    let plain: String = digits.chars().filter(|c| *c != '_').collect();
    if plain.len() > 1 && plain.starts_with('0') {
        return Err(invalid_int(digits, span));
    }
    let too_large = || {
        Diagnostic::new(
            Code::E1007,
            span,
            format!("integer literal `{digits}` is too large"),
        )
        .label("larger than 2^53 - 1, the largest integer that JSON keeps exact")
        .help("use a number up to 9_007_199_254_740_991")
    };
    let mut value: u64 = 0;
    for c in plain.chars() {
        let d = u64::from(c.to_digit(10).ok_or_else(|| invalid_int(digits, span))?);
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(d))
            .ok_or_else(too_large)?;
    }
    if value > MAX_LITERAL {
        return Err(too_large());
    }
    Ok(value)
}

fn checked_i64(value: u64, span: Span) -> Result<i64, Diagnostic> {
    i64::try_from(value).map_err(|_| {
        Diagnostic::new(Code::E1007, span, "integer literal is too large")
            .help("use a number up to 9_007_199_254_740_991")
    })
}

/// Section 3.6: an identifier or a keyword.
fn classify_word(word: &str, span: Span) -> Result<Kind, Diagnostic> {
    if !word.is_ascii() {
        return Err(Diagnostic::new(
            Code::E1019,
            span,
            format!("non-ASCII character in name `{word}`"),
        )
        .help("use English ASCII names; Polish text belongs in comments and labels"));
    }
    if word.starts_with('_') || word.chars().any(|c| c.is_ascii_uppercase()) {
        return Err(Diagnostic::new(
            Code::E1009,
            span,
            format!("uppercase letter or leading `_` in name `{word}`"),
        )
        .label("names are snake_case")
        .help(format!("write `{}`", snake_case(word))));
    }
    if word.chars().count() > MAX_NAME {
        return Err(Diagnostic::new(
            Code::E1037,
            span,
            format!(
                "name is longer than 64 characters ({} characters)",
                word.chars().count()
            ),
        )
        .help("shorten the name"));
    }
    Ok(match KEYWORDS.iter().find(|k| **k == word) {
        Some(k) => Kind::Keyword(k),
        None => Kind::Ident(word.to_owned()),
    })
}

/// `trainCard` -> `train_card`, `_deck` -> `deck`.
pub(crate) fn snake_case(word: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in word.chars() {
        if c.is_ascii_uppercase() {
            if prev_lower && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            prev_lower = false;
        } else {
            out.push(c);
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        }
    }
    let trimmed = out.trim_start_matches('_');
    if trimmed.is_empty() || trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        format!(
            "name_{}",
            trimmed.trim_start_matches(|c: char| !c.is_ascii_alphabetic())
        )
        .trim_end_matches('_')
        .to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// A string literal on one line, with escapes `\"`, `\\` and `\n`.
fn lex_string(cur: &mut Cursor<'_>) -> Result<String, Diagnostic> {
    let start = cur.col;
    cur.bump();
    let mut out = String::new();
    loop {
        let Some(c) = cur.peek() else {
            return Err(Diagnostic::new(
                Code::E1004,
                Span::new(cur.line, start, cur.line, cur.col),
                "unterminated string",
            )
            .label("the string is not closed on this line")
            .help("close the string on the same line"));
        };
        if c == '"' {
            cur.bump();
            return Ok(out);
        }
        if c == '\\' {
            match cur.peek_at(1) {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some(other) => {
                    return Err(Diagnostic::new(
                        Code::E1005,
                        cur.span_len(2),
                        format!("invalid escape `\\{}` in a string", other.escape_debug()),
                    )
                    .help("use `\\\"`, `\\\\` or `\\n`"));
                }
                None => {
                    return Err(Diagnostic::new(
                        Code::E1004,
                        Span::new(cur.line, start, cur.line, cur.col.saturating_add(1)),
                        "unterminated string",
                    )
                    .help("close the string on the same line"));
                }
            }
            cur.bump_n(2);
            continue;
        }
        out.push(c);
        cur.bump();
    }
}

/// Section 3.5: `@assume A<n> "<text>"` and nothing else on the line.
fn lex_annotation(cur: &mut Cursor<'_>) -> Result<Annotation, Diagnostic> {
    let line = cur.line;
    let at = cur.col;
    let whole = cur.rest.trim_end_matches(is_space);
    let line_span = Span::new(
        line,
        at,
        line,
        at.saturating_add(u32_of(whole.chars().count())),
    );
    let malformed = |why: &str| {
        Diagnostic::new(
            Code::E1029,
            line_span,
            format!("malformed `@assume`: {why}"),
        )
        .help("write `@assume A1 \"text\"` directly above the line it is about")
    };
    cur.bump();
    let name = cur.take_while(|c| c.is_ascii_alphanumeric() || c == '_');
    if name.is_empty() {
        return Err(malformed("no annotation name after `@`"));
    }
    if name != "assume" {
        return Err(Diagnostic::new(
            Code::E1030,
            Span::new(line, at, line, cur.col),
            format!("unknown annotation `@{name}`"),
        )
        .help("the only annotation is `@assume`; use `//` for notes"));
    }
    if cur.peek() != Some(' ') {
        return Err(malformed("expected one space and an id such as `A1`"));
    }
    cur.bump();
    if cur.peek() != Some('A') {
        return Err(malformed("the id must be `A` and a number, such as `A1`"));
    }
    cur.bump();
    let number = cur.take_while(|c| c.is_ascii_digit());
    if number.is_empty() || number.starts_with('0') {
        return Err(malformed(
            "the id must be `A` and a positive number without leading zeros, such as `A1`",
        ));
    }
    if cur.peek().is_some_and(is_word_char) {
        return Err(malformed("the id must be `A` and a number, such as `A1`"));
    }
    if cur.peek() != Some(' ') || cur.peek_at(1) != Some('"') {
        return Err(malformed(
            "expected one space and the text in double quotes",
        ));
    }
    cur.bump();
    let text = lex_string(cur)?;
    if !cur.rest.trim_end_matches(is_space).is_empty() {
        return Err(malformed(
            "nothing may follow the text on an `@assume` line",
        ));
    }
    Ok(Annotation {
        id: format!("A{number}"),
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Kind> {
        lex(src).unwrap().into_iter().map(|t| t.kind).collect()
    }

    fn code(src: &str) -> Code {
        lex(src).unwrap_err().code
    }

    // US-102 D-5: newlines are tokens except inside parentheses and after a
    // comma; their comments become inner comments of the next token.
    #[test]
    fn newlines_and_comments() {
        let toks = lex("a(b,  // x\n  c)  // y\nd").unwrap();
        let k: Vec<&Kind> = toks.iter().map(|t| &t.kind).collect();
        assert!(matches!(k[0], Kind::Ident(s) if s == "a"));
        assert!(matches!(k[3], Kind::Punct(Punct::Comma)));
        assert!(matches!(k[4], Kind::Ident(s) if s == "c"));
        assert_eq!(toks[4].inner, vec![" x".to_owned()]);
        assert!(matches!(
            k[6],
            Kind::Nl { comment: Some(c) } if c == " y"
        ));
        assert!(matches!(k.last(), Some(Kind::Eof)));
    }

    // US-102 D-5: literal rules of section 3.8.
    #[test]
    fn literals() {
        assert_eq!(kinds("10_000")[0], Kind::Int(10_000));
        assert_eq!(kinds("55%")[0], Kind::Percent(55));
        assert_eq!(kinds("3pp")[0], Kind::Pp(3));
        assert_eq!(
            kinds("9_007_199_254_740_991")[0],
            Kind::Int(9_007_199_254_740_991)
        );
        assert_eq!(code("010"), Code::E1006);
        assert_eq!(code("3abc"), Code::E1006);
        assert_eq!(code("1e"), Code::E1006);
        assert_eq!(code("2e5x"), Code::E1006);
        assert_eq!(code("1e-3"), Code::E1006);
        assert_eq!(code("1_"), Code::E1006);
        assert_eq!(code("1__0"), Code::E1006);
        assert_eq!(code("0.5"), Code::E1008);
        assert_eq!(code("1e3"), Code::E1008);
        assert_eq!(code("1E3"), Code::E1008);
        assert_eq!(code("2.5e3"), Code::E1008);
        assert_eq!(code("1..20"), Code::E1020);
        assert_eq!(code("1 ..= 2"), Code::E1020);
        assert_eq!(code("9_007_199_254_740_992"), Code::E1007);
        assert_eq!(code("99999999999999999999999"), Code::E1007);
        assert_eq!(
            kinds("\"a\\\"b\\\\c\\nd\"")[0],
            Kind::Str("a\"b\\c\nd".to_owned())
        );
        assert_eq!(code("\"a\\tb\""), Code::E1005);
        assert_eq!(code("\"ab"), Code::E1004);
    }

    // US-102 D-5: names (section 3.6).
    #[test]
    fn names() {
        assert_eq!(code("trainCard"), Code::E1009);
        assert_eq!(code("_deck"), Code::E1009);
        assert_eq!(code("ręka"), Code::E1019);
        assert_eq!(code(&"a".repeat(65)), Code::E1037);
        assert_eq!(kinds(&"a".repeat(64))[0], Kind::Ident("a".repeat(64)));
        assert_eq!(kinds("end")[0], Kind::Keyword("end"));
        assert_eq!(snake_case("trainCard"), "train_card");
        assert_eq!(snake_case("TrainCard"), "train_card");
        assert_eq!(snake_case("_deck"), "deck");
    }

    // US-102 D-5: wrong operators (section 3.9).
    #[test]
    fn operators() {
        assert_eq!(code("a && b"), Code::E1013);
        assert_eq!(code("a || b"), Code::E1013);
        assert_eq!(code("!a"), Code::E1013);
        assert_eq!(kinds("a != b")[1], Kind::Punct(Punct::NotEq));
        assert_eq!(code("a % b"), Code::E1021);
        assert_eq!(code("a;"), Code::E1014);
        assert_eq!(code("/* c */"), Code::E1032);
        assert_eq!(code("a # b"), Code::E1003);
        assert_eq!(code("a → b"), Code::E1003);
    }

    // US-102 T-4: annotation lines (section 3.5).
    #[test]
    fn annotations() {
        assert_eq!(
            kinds("@assume A12 \"Why.\"")[0],
            Kind::Annotation(Annotation {
                id: "A12".to_owned(),
                text: "Why.".to_owned()
            })
        );
        for bad in [
            "@assume a1 \"x\"",
            "@assume A01 \"x\"",
            "@assume A0 \"x\"",
            "@assume A1 x",
            "@assume A1 \"x\" \"y\"",
            "@assume  A1 \"x\"",
            "@assume A1 \"x\"  // c",
            "@ assume A1 \"x\"",
        ] {
            assert_eq!(code(bad), Code::E1029, "{bad}");
        }
        assert_eq!(code("@note A1 \"x\""), Code::E1030);
    }

    // US-102 D-9: the header check of section 3.2.
    #[test]
    fn header() {
        assert!(check_header("dsl 0").is_ok());
        assert!(check_header("// c\n\n  dsl 0  // v\n").is_ok());
        for (src, code) in [
            ("dsl 1", Code::E1001),
            ("dsl 01", Code::E1001),
            ("dsl 0.1", Code::E1001),
            ("dsl x", Code::E1001),
            ("dsl", Code::E1002),
            ("dslx 0", Code::E1002),
            ("", Code::E1002),
            ("game g {", Code::E1002),
            ("/// doc\ndsl 0", Code::E1031),
            ("dsl 0 game", Code::E1035),
        ] {
            assert_eq!(check_header(src).unwrap_err().code, code, "{src:?}");
        }
        let e = check_header("\n  dsl 12").unwrap_err();
        assert!(e.span.same_place(&Span::new(2, 7, 2, 9)), "{e:?}");
    }

    // US-102 D-5: columns count Unicode scalar values (spec 1).
    #[test]
    fn columns_count_characters() {
        let toks = lex("\"ąę\" x").unwrap();
        assert!(toks[1].span.same_place(&Span::new(1, 6, 1, 7)));
        let e = decode(b"ab\n\xc4\x85\xff").unwrap_err();
        assert_eq!(e.code, Code::E1003);
        assert!(e.span.same_place(&Span::new(2, 2, 2, 3)), "{e:?}");
    }
}
