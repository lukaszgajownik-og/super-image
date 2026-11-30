//! Constructs of DSL 0 that this parser does not read yet (`E1042`).
//!
//! US-207 added constructs to version 0 of the language (spec sections
//! 7.4, 7.8, 7.10, 7.15, 8.5, 8.7, 9.1, 9.8, 9.9); the parser reads them from
//! US-208 on. Until then a file that uses one is valid DSL 0 that this
//! rulesmith cannot check, which is not the designer's mistake: the error
//! says so instead of "expected `enum`, found `table`". The parser's error
//! is replaced here when the token it stopped at, and the tokens around it,
//! are one of those constructs.

use crate::diagnostic::{Code, Diagnostic};
use crate::lexer::{Kind, Punct, Token};

/// One construct: what to call it and where the spec defines it.
struct Construct {
    what: &'static str,
    without: &'static str,
    section: &'static str,
}

/// `d` itself, or `E1042` when `d` stopped at a construct of US-207.
pub(crate) fn classify(d: Diagnostic, toks: &[Token]) -> Diagnostic {
    let Some(i) = toks
        .iter()
        .position(|t| t.span.line == d.span.line && t.span.column == d.span.column)
    else {
        return d;
    };
    let Some(c) = construct(&d, toks, i) else {
        return d;
    };
    let span = toks.get(i).map_or(d.span, |t| t.span);
    Diagnostic::new(
        Code::E1042,
        span,
        format!(
            "{} is not supported by this version of rulesmith yet",
            c.what
        ),
    )
    .label("part of DSL 0, not read yet")
    .note(format!(
        "part of DSL 0 (spec section {}), support is planned",
        c.section
    ))
    .help(format!(
        "rewrite this part without {}, or use a newer rulesmith",
        c.without
    ))
}

fn kw(t: Option<&Token>, word: &str) -> bool {
    matches!(t.map(|t| &t.kind), Some(Kind::Keyword(k)) if *k == word)
}

fn ident(t: Option<&Token>, word: &str) -> bool {
    matches!(t.map(|t| &t.kind), Some(Kind::Ident(w)) if w == word)
}

fn punct(t: Option<&Token>, p: Punct) -> bool {
    matches!(t.map(|t| &t.kind), Some(Kind::Punct(q)) if *q == p)
}

fn construct(d: &Diagnostic, toks: &[Token], i: usize) -> Option<Construct> {
    let t = toks.get(i);
    // The keywords start their item: first on the line, not used as a
    // name (`zone procedures` stays `E1018`).
    let starts_item = d.code != Code::E1018 && line_start(toks, i) == i;
    for (word, what, section) in [
        ("table", "`table`", "7.4"),
        ("faces", "`faces`", "7.4"),
        ("procedures", "the `procedures` section", "7.15"),
        ("procedure", "`procedure`", "7.15"),
        ("do", "`do`", "9.9"),
    ] {
        if starts_item && kw(t, word) {
            return Some(Construct {
                what,
                without: if word == "procedures" {
                    "`procedures`"
                } else {
                    what
                },
                section,
            });
        }
    }
    if d.code == Code::E1026 && punct(toks.get(i.saturating_add(1)), Punct::Colon) {
        for (word, what) in [
            ("when", "`when:` in a step"),
            ("repeat", "`repeat:` in a step"),
            ("otherwise", "`otherwise:` in a step"),
        ] {
            if ident(t, word) && opener(toks, i).as_deref() == Some("step") {
                return Some(Construct {
                    what,
                    without: "step guards, `repeat:` and `otherwise:`",
                    section: "7.8",
                });
            }
        }
    }
    if d.code != Code::E1010 {
        return None;
    }
    // `edge track(length: ...)`: fields of an edge type.
    if punct(t, Punct::LParen) && kw(i.checked_sub(2).and_then(|k| toks.get(k)), "edge") {
        return Some(Construct {
            what: "fields of an edge type",
            without: "edge fields",
            section: "7.5",
        });
    }
    let start = line_start(toks, i);
    if kw(toks.get(start), "move") {
        let between = toks.get(start.saturating_add(1)..i).unwrap_or_default();
        let from_before = between
            .iter()
            .any(|x| matches!(x.kind, Kind::Keyword("from")));
        let from_after = toks
            .iter()
            .skip(i)
            .take_while(|x| !matches!(x.kind, Kind::Nl { .. } | Kind::Eof))
            .any(|x| matches!(x.kind, Kind::Keyword("from")));
        if kw(t, "to") && !from_before && !from_after {
            return Some(Construct {
                what: "moving one component (`move <component> to`)",
                without: "`move <component> to`",
                section: "9.8",
            });
        }
        if matches!(t.map(|t| &t.kind), Some(Kind::Ident(_))) && !from_before && from_after {
            return Some(Construct {
                what: "a component pattern in `move`",
                without: "the pattern",
                section: "9.1",
            });
        }
    }
    if kw(t, "if") || kw(t, "for") {
        let (open, inner) = open_paren(toks, i)?;
        let at_depth =
            |p: &dyn Fn(&Kind) -> bool| inner.iter().any(|(k, depth)| *depth == 0 && p(k));
        if kw(t, "if") && at_depth(&|k| matches!(k, Kind::Keyword("for"))) {
            return Some(Construct {
                what: "`if` in a comprehension",
                without: "the filter",
                section: "8.5",
            });
        }
        if kw(t, "for") && at_depth(&|k| matches!(k, Kind::Punct(Punct::Comma))) && open > 0 {
            return Some(Construct {
                what: "a comprehension after other arguments",
                without: "`connected` and `longest_trail`",
                section: "8.7",
            });
        }
    }
    // `on: turn_end` (an event without a zone).
    let prev = i.checked_sub(1).and_then(|k| toks.get(k));
    let before = i.checked_sub(2).and_then(|k| toks.get(k));
    let on = i.checked_sub(3).and_then(|k| toks.get(k));
    if matches!(prev.map(|t| &t.kind), Some(Kind::Ident(_)))
        && punct(before, Punct::Colon)
        && ident(on, "on")
    {
        return Some(Construct {
            what: "an event without a zone (`turn_end`)",
            without: "`turn_end`",
            section: "7.10",
        });
    }
    None
}

/// The first token of the line of token `i`.
fn line_start(toks: &[Token], i: usize) -> usize {
    let line = toks.get(i).map_or(0, |t| t.span.line);
    let mut k = i;
    while let Some(prev) = k.checked_sub(1) {
        match toks.get(prev) {
            Some(t) if t.span.line == line && !matches!(t.kind, Kind::Nl { .. }) => k = prev,
            _ => break,
        }
    }
    k
}

/// The innermost `(` still open before token `i` in its statement, and the
/// tokens between it and `i` with their depth relative to it.
fn open_paren(toks: &[Token], i: usize) -> Option<(usize, Vec<(Kind, u32)>)> {
    let mut depth: u32 = 0;
    let mut k = i;
    let mut inner = Vec::new();
    while let Some(prev) = k.checked_sub(1) {
        let t = toks.get(prev)?;
        match t.kind {
            Kind::Punct(Punct::RParen) => depth = depth.saturating_add(1),
            Kind::Punct(Punct::LParen) => {
                if depth == 0 {
                    inner.reverse();
                    return Some((prev, inner));
                }
                depth = depth.saturating_sub(1);
            }
            Kind::Nl { .. } | Kind::Punct(Punct::LBrace | Punct::RBrace) => return None,
            _ => {}
        }
        inner.push((t.kind.clone(), depth));
        k = prev;
    }
    None
}

/// The first word of the line that opens the block around token `i`.
fn opener(toks: &[Token], i: usize) -> Option<String> {
    let mut depth: u32 = 0;
    let mut k = i;
    while let Some(prev) = k.checked_sub(1) {
        let t = toks.get(prev)?;
        match t.kind {
            Kind::Punct(Punct::RBrace) => depth = depth.saturating_add(1),
            Kind::Punct(Punct::LBrace) => {
                if depth == 0 {
                    let first = line_start(toks, prev);
                    return toks
                        .get(first..=prev)?
                        .iter()
                        .find(|x| !matches!(x.kind, Kind::Punct(Punct::RBrace)))
                        .map(|x| x.text.clone());
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        k = prev;
    }
    None
}
