//! How `check` presents a parser error (US-104 brief, sections 6, 7 and
//! 10): the texts of the brief, notes with context, and a certain fix
//! (`suggestion`) where there is one.
//!
//! The parser returns its first error with a code, a span, a help line and
//! the structural facts it knows (US-102, [`Hint`]): which one mark it
//! expected, whether the file ended inside a block, whether `elif` follows
//! the `}` of a branch. A fix is offered only when those facts make it
//! certain (brief section 7); its text and place come from the source
//! around the span (is `;` the last code on its line, which blocks are
//! still open at the end of the file). Messages are never read.

use crate::diagnostic::{Code, Diagnostic, Hint};
use crate::lexer::{self, Kind, Punct, Token};
use crate::span::Span;

/// The presented form of the parser error `d` for the normalised text
/// `text` (BOM removed, CRLF read as LF). `had_bom`: the file started with
/// a byte order mark, so an empty `text` is not an empty file.
pub(crate) fn present(d: Diagnostic, text: &str, had_bom: bool) -> Diagnostic {
    let snippet = slice(text, d.span);
    match (d.code, d.hint_of()) {
        (Code::E1002, _) => missing_header(d, text, had_bom),
        (Code::E1003, _) => d.label("not allowed here"),
        (Code::E1009, _) => snake_case(d, text, &snippet),
        (Code::E1010, Some(Hint::UnclosedBlock)) => unclosed(d, text),
        (
            Code::E1010,
            Some(Hint::Expected {
                punct,
                at_eof,
                at_eol,
            }),
        ) => insert_punct(d, text, punct, at_eof, at_eol),
        (Code::E1038, Some(Hint::OperatorChain)) => {
            let mut d = d;
            d.help = Some("split the expression with `let`, or use `sum(...)`".into());
            d
        }
        (code, _) => present_by_code(code, d, text, &snippet),
    }
}

/// The presentations that depend on the code and the text of the span only.
fn present_by_code(code: Code, d: Diagnostic, text: &str, snippet: &str) -> Diagnostic {
    match code {
        Code::E1011 => brace_line(d, text),
        Code::E1012 => {
            let span = d.span;
            let mut d = d;
            d.message = "expected `==`, found `=`".into();
            d.label("`=` changes state, a condition compares")
                .help("replace `=` with `==`")
                .suggest(span, "==")
        }
        Code::E1013 => {
            let word = match snippet {
                "&&" => "and",
                "||" => "or",
                _ => "not",
            };
            let span = d.span;
            let replacement = spaced(text, span, word, snippet != "!");
            let mut d = d;
            d.message = format!("`{snippet}` is not an operator");
            d.label(format!("use `{word}`"))
                .help(format!("use `{word}`"))
                .suggest(span, replacement)
        }
        Code::E1014 => semicolon(d, text),
        Code::E1015 => else_if(d, text, snippet),
        Code::E1017 => {
            let mut d = d;
            d.message = "comparisons cannot be chained".into();
            d
        }
        Code::E1020 => {
            let span = d.span;
            let replacement = spaced(text, span, "to", true);
            let mut d = d;
            d.message = "`..` is not a range".into();
            d.label("ranges are written with `to`")
                .suggest(span, replacement)
        }
        Code::E1021 if snippet == "%" => {
            let span = d.span;
            let replacement = spaced(text, span, "mod", true);
            d.label("use `mod`").suggest(span, replacement)
        }
        Code::E1034 => {
            let span = d.span;
            d.suggest(span, "")
        }
        _ => d,
    }
}

/// The characters of a one-line span.
fn slice(text: &str, span: Span) -> String {
    if span.line != span.end_line || span.is_unknown() {
        return String::new();
    }
    let Some(line) = text.split('\n').nth(index(span.line)) else {
        return String::new();
    };
    let from = index(span.column);
    let len = index(span.end_column).saturating_sub(from);
    line.chars().skip(from).take(len).collect()
}

/// A 1-based line or column as a 0-based index.
fn index(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX).saturating_sub(1)
}

fn column(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX).saturating_add(1)
}

/// The line of a span as characters.
fn line_chars(text: &str, line: u32) -> Vec<char> {
    text.split('\n')
        .nth(index(line))
        .map(|l| l.chars().collect())
        .unwrap_or_default()
}

/// `word` with a space on each side where the source has none.
fn spaced(text: &str, span: Span, word: &str, after: bool) -> String {
    let chars = line_chars(text, span.line);
    let before = index(span.column)
        .checked_sub(1)
        .and_then(|i| chars.get(i))
        .is_some_and(|c| !c.is_whitespace());
    let next = chars
        .get(index(span.end_column))
        .is_some_and(|c| !c.is_whitespace());
    let mut out = String::new();
    if before {
        out.push(' ');
    }
    out.push_str(word);
    if (after && next) || (!after && next) {
        out.push(' ');
    }
    out
}

/// `E1002`: the first word of the first significant line, or `1:1` in a
/// file without code.
fn missing_header(mut d: Diagnostic, text: &str, had_bom: bool) -> Diagnostic {
    d.label = None;
    let significant = text.split('\n').enumerate().find(|(_, l)| {
        let t = l.trim_start();
        !t.is_empty() && !t.starts_with("//")
    });
    let Some((i, line)) = significant else {
        let note = if text.is_empty() && !had_bom {
            "the file is empty"
        } else {
            "the file has no code, only comments and blank lines"
        };
        d.span = Span::point(1, 1);
        return d
            .note(note)
            .help("add `dsl 0` as the first line")
            .suggest(Span::point(1, 1), "dsl 0\n");
    };
    let line_no = column(i);
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let rest: Vec<char> = line.chars().skip(indent).collect();
    let word_len = match rest.first() {
        Some(c) if c.is_alphanumeric() || *c == '_' => rest
            .iter()
            .take_while(|c| c.is_alphanumeric() || **c == '_')
            .count(),
        _ => 1,
    };
    let start = column(indent);
    let end = start.saturating_add(u32::try_from(word_len).unwrap_or(1));
    d.span = Span::new(line_no, start, line_no, end);
    d.label("expected `dsl 0` before this line")
        .help("add `dsl 0` as the first line")
        .suggest(Span::point(line_no, 1), "dsl 0\n\n")
}

/// `E1009`: the `snake_case` form, if no other name is spelled like it.
fn snake_case(mut d: Diagnostic, text: &str, word: &str) -> Diagnostic {
    if word.is_empty() {
        return d;
    }
    let fixed = lexer::snake_case(word);
    d.message = format!("name `{word}` is not in snake_case");
    if fixed.is_empty() || fixed == word || has_word(text, &fixed) {
        return d;
    }
    let span = d.span;
    d.suggest(span, fixed)
}

/// `true` when `word` occurs in `text` with no name character around it.
fn has_word(text: &str, word: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|s| s.chars().next_back());
        let after = text
            .get(at.saturating_add(word.len())..)
            .and_then(|s| s.chars().next());
        !before.is_some_and(is_name) && !after.is_some_and(is_name)
    })
}

/// `E1010` at the end of the file: which blocks are still open.
fn unclosed(mut d: Diagnostic, text: &str) -> Diagnostic {
    let open = open_blocks(text);
    let eof = end_of_code(text);
    d.message = "unexpected end of file, expected `}`".into();
    d.span = eof;
    d.help = None;
    let Some((name, line)) = open.last() else {
        return d.help("add `}` on a new line at the end of the file");
    };
    d = d
        .label(format!("`{name}` is not closed"))
        .note(format!("`{name}` opens at line {line}"));
    if open.len() == 1 {
        return d
            .help("add `}` on a new line at the end of the file")
            .suggest(eof, "\n}");
    }
    let list: Vec<String> = open
        .iter()
        .rev()
        .map(|(n, l)| format!("`{n}` (line {l})"))
        .collect();
    d.help(format!("close {}", crate::validate::and_list(&list)))
}

/// The blocks open at the end of the file, outermost first: the first word
/// of the line that opens each, and that line.
fn open_blocks(text: &str) -> Vec<(String, u32)> {
    let Ok(tokens) = lexer::lex(text) else {
        return Vec::new();
    };
    let mut stack: Vec<(String, u32)> = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        match t.kind {
            Kind::Punct(Punct::LBrace) => {
                let line = t.span.line;
                let first = tokens
                    .iter()
                    .take(i)
                    .filter(|x| x.span.line == line)
                    .find(|x| !matches!(x.kind, Kind::Punct(Punct::RBrace)))
                    .map_or_else(|| "{".to_owned(), |x| x.text.clone());
                stack.push((first, line));
            }
            Kind::Punct(Punct::RBrace) => {
                stack.pop();
            }
            _ => {}
        }
    }
    stack
}

/// The empty span just after the last character that is not white space.
fn end_of_code(text: &str) -> Span {
    for (i, line) in text
        .split('\n')
        .enumerate()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let trimmed = line.trim_end();
        if !trimmed.is_empty() {
            return Span::point(column(i), column(trimmed.chars().count()));
        }
    }
    Span::point(1, 1)
}

/// `E1010` where the parser expected exactly one mark. The help names only
/// the insertion; the fix inserts the mark right after the previous token
/// when that is certain:
/// - never at the end of the file (more may be missing than this mark);
/// - `)` only when no operator stands between the open `(` and the token
///   found at the depth of that `(`: `sum(count(pile(p)) for p in players
///   == 52` gets it, `count(heap(which) >= amount }` does not, since the
///   `)` may belong before `>=`;
/// - `:` after a property key, `,` and `}` (end of a one-line block).
fn insert_punct(
    mut d: Diagnostic,
    text: &str,
    punct: &'static str,
    at_eof: bool,
    at_eol: bool,
) -> Diagnostic {
    let Ok(tokens) = lexer::lex(text) else {
        return d;
    };
    let at = tokens
        .iter()
        .position(|t| t.span.line == d.span.line && t.span.column == d.span.column);
    let prev_end = at
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| tokens.get(i))
        .filter(|t| !matches!(t.kind, Kind::Nl { .. } | Kind::Eof))
        .map(|t| Span::point(t.span.end_line, t.span.end_column));
    let found = if at_eol {
        "the end of the line".to_owned()
    } else {
        let snippet = slice(text, d.span);
        if snippet.is_empty() {
            "here".to_owned()
        } else {
            format!("before `{snippet}`")
        }
    };
    d.help = Some(if at_eof {
        format!("insert `{punct}` at the end of the file")
    } else if at_eol {
        format!("insert `{punct}` at {found}")
    } else {
        format!("insert `{punct}` {found}")
    });
    let certain = !at_eof
        && match punct {
            ")" => at.is_some_and(|i| no_operator_in_open_paren(&tokens, i)),
            "}" => at_eol,
            ":" | "," => !at_eol,
            _ => false,
        };
    match (certain, prev_end) {
        (true, Some(span)) => d.suggest(span, punct),
        _ => d,
    }
}

/// `true` when, between the innermost open `(` before token `i` and token
/// `i`, no binary operator stands at the depth of that `(`.
fn no_operator_in_open_paren(tokens: &[Token], i: usize) -> bool {
    let mut depth: u32 = 0;
    let mut k = i;
    while let Some(prev) = k.checked_sub(1) {
        let Some(t) = tokens.get(prev) else {
            return false;
        };
        match &t.kind {
            Kind::Punct(Punct::RParen) => depth = depth.saturating_add(1),
            Kind::Punct(Punct::LParen) => {
                if depth == 0 {
                    return true;
                }
                depth = depth.saturating_sub(1);
            }
            Kind::Punct(
                Punct::EqEq
                | Punct::NotEq
                | Punct::Lt
                | Punct::Le
                | Punct::Gt
                | Punct::Ge
                | Punct::Plus
                | Punct::Minus
                | Punct::Star
                | Punct::Slash
                | Punct::Comma,
            )
            | Kind::Keyword("and" | "or" | "not" | "mod")
                if depth == 0 =>
            {
                return false;
            }
            Kind::Nl { .. } | Kind::Punct(Punct::LBrace | Punct::RBrace) => return false,
            _ => {}
        }
        k = prev;
    }
    false
}

/// `E1011`: join `{` to the end of its header line.
fn brace_line(d: Diagnostic, text: &str) -> Diagnostic {
    let Some(prev) = previous_code(text, d.span) else {
        return d;
    };
    let span = Span::new(prev.line, prev.column, d.span.end_line, d.span.end_column);
    d.suggest(span, " {")
}

/// The point after the last non-space character before `span`, if only
/// white space (no comment) lies between.
fn previous_code(text: &str, span: Span) -> Option<Span> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut line = index(span.line);
    let mut upto = index(span.column);
    loop {
        let chars: Vec<char> = lines.get(line)?.chars().collect();
        let before: Vec<char> = chars.iter().take(upto).copied().collect();
        if let Some(last) = before.iter().rposition(|c| !c.is_whitespace()) {
            // A `//` comment on that line would be swallowed.
            let code: String = before.iter().collect();
            if code.contains("//") {
                return None;
            }
            return Some(Span::point(column(line), column(last.saturating_add(1))));
        }
        line = line.checked_sub(1)?;
        upto = usize::MAX;
    }
}

/// `E1014`: delete `;` when it is the last code on its line.
fn semicolon(mut d: Diagnostic, text: &str) -> Diagnostic {
    d.message = "unexpected `;`".into();
    d.help = None;
    let chars = line_chars(text, d.span.line);
    let rest: String = chars.iter().skip(index(d.span.end_column)).collect();
    let rest = rest.trim_start();
    let last = rest.is_empty() || rest.starts_with("//");
    let span = d.span;
    let d = d.label("a new line ends the item").help("remove the `;`");
    if last { d.suggest(span, "") } else { d }
}

/// `E1015`: `elif` and friends, or `else` on a new line.
fn else_if(mut d: Diagnostic, text: &str, word: &str) -> Diagnostic {
    let span = d.span;
    let hint = d.hint_of();
    if word == "else" {
        d.message = "`else` must follow `}` on the same line".into();
        // Only an `else` on the line after the `}` of a branch is fixed by
        // joining the lines.
        let prev = previous_code(text, span).filter(|_| hint == Some(Hint::ElseOnNewLine));
        let Some(prev) = prev else {
            return d;
        };
        return d.label("on a new line").suggest(
            Span::new(prev.line, prev.column, span.line, span.column),
            " ",
        );
    }
    d.help = None;
    let d = d
        .label("use `else if`")
        .help(format!("replace `{word}` with `else if`"));
    // `else if` is a fix only right after the `}` of an `if` branch.
    if hint == Some(Hint::ElifAfterBrace) {
        d.suggest(span, "else if")
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(src: &str) -> Diagnostic {
        let text = lexer::normalize(src);
        match crate::parse(src) {
            Ok(_) => panic!("parsed: {src}"),
            Err(d) => present(d, &text, src.starts_with('\u{feff}')),
        }
    }

    // US-104 D-7: the fixes of the brief's table for syntax errors.
    #[test]
    fn us104_parser_fixes() {
        let d = err("dsl 0\n\ninvariants {\n  invariant i: turns = 3\n}\n");
        assert_eq!(d.message, "expected `==`, found `=`");
        assert_eq!(
            d.suggestion().map(|s| s.replacement.clone()),
            Some("==".to_owned())
        );

        let d = err("dsl 0\n\ngame g {\n  title: \"x\";\n}\n");
        assert_eq!(d.code, Code::E1014);
        assert_eq!(
            d.suggestion().map(|s| s.replacement.clone()),
            Some(String::new())
        );

        let d = err("dsl 0\n\ngame g {\n  title: \"x\"\n");
        assert_eq!(d.message, "unexpected end of file, expected `}`");
        assert_eq!(d.span, Span::point(4, 13));
        assert_eq!(d.label.as_deref(), Some("`game` is not closed"));
        assert_eq!(d.notes(), vec!["`game` opens at line 3".to_owned()]);
        let s = d
            .suggestion()
            .cloned()
            .unwrap_or_else(|| panic!("no suggestion"));
        assert_eq!(
            (s.span, s.replacement.as_str()),
            (Span::point(4, 13), "\n}")
        );

        let d = err("");
        assert_eq!(d.code, Code::E1002);
        assert_eq!(d.notes(), vec!["the file is empty".to_owned()]);
        let d = err("// only\n");
        assert_eq!(
            d.notes(),
            vec!["the file has no code, only comments and blank lines".to_owned()]
        );
        let d = err("Nim for two\n");
        assert_eq!(d.span, Span::new(1, 1, 1, 4));
        assert_eq!(
            d.suggestion().map(|s| s.replacement.clone()),
            Some("dsl 0\n\n".to_owned())
        );

        let d = err("dsl 0\n\ninvariants {\n  invariant i: a && b\n}\n");
        assert_eq!(d.message, "`&&` is not an operator");
        assert_eq!(
            d.suggestion().map(|s| s.replacement.clone()),
            Some("and".to_owned())
        );
        let d = err("dsl 0\n\ninvariants {\n  invariant i: a&&b\n}\n");
        assert_eq!(
            d.suggestion().map(|s| s.replacement.clone()),
            Some(" and ".to_owned())
        );
    }

    // US-104 D-7: several open blocks name them all and suggest nothing.
    #[test]
    fn us104_unclosed_blocks_without_suggestion() {
        let d = err("dsl 0\n\nactions {\n  action a {\n    effect {\n      shuffle b\n");
        assert_eq!(
            d.help.as_deref(),
            Some("close `effect` (line 5), `action` (line 4) and `actions` (line 3)")
        );
        assert!(d.suggestion().is_none());
    }
}
