//! Finding names inside AST nodes.
//!
//! The AST keeps one span per node (section 13.1), not one per name: the
//! name of a declaration, the names of a `choose:` list or of an enum, the
//! target of `deal` and the value of `visibility:` have none. Diagnostics
//! should mark exactly the name (US-104 brief, section 6), so the validator
//! looks the name up in the tokens of the source, inside the span of the
//! node that holds it. Without the source (an AST read from JSON) it falls
//! back to the span of the node.

use crate::lexer::{self, Kind, Punct};
use crate::span::Span;

/// One token that can be looked up: a word (identifier or keyword) or a
/// punctuation mark.
#[derive(Clone, Debug)]
struct Word {
    text: String,
    span: Span,
    punct: bool,
}

/// The words and punctuation of a source file, in order.
#[derive(Clone, Debug, Default)]
pub(crate) struct Locator {
    words: Vec<Word>,
}

fn pos(span: Span) -> (u32, u32) {
    (span.line, span.column)
}

fn end(span: Span) -> (u32, u32) {
    (span.end_line, span.end_column)
}

/// `true` when `inner` lies inside `outer`.
fn inside(inner: Span, outer: Span) -> bool {
    pos(inner) >= pos(outer) && end(inner) <= end(outer)
}

impl Locator {
    /// Lexes normalised source text; a text that does not lex gives an empty
    /// locator, so every lookup falls back to the node span.
    pub(crate) fn new(text: &str) -> Locator {
        let Ok(tokens) = lexer::lex(text) else {
            return Locator::default();
        };
        let words = tokens
            .into_iter()
            .filter_map(|t| match t.kind {
                Kind::Ident(name) => Some(Word {
                    text: name,
                    span: t.span,
                    punct: false,
                }),
                Kind::Keyword(k) => Some(Word {
                    text: k.to_owned(),
                    span: t.span,
                    punct: false,
                }),
                Kind::Int(_) => Some(Word {
                    text: t.text,
                    span: t.span,
                    punct: false,
                }),
                Kind::Punct(p) => Some(Word {
                    text: p.as_str().to_owned(),
                    span: t.span,
                    punct: true,
                }),
                _ => None,
            })
            .collect();
        Locator { words }
    }

    fn within(&self, region: Span) -> impl Iterator<Item = &Word> {
        self.words
            .iter()
            .filter(move |w| !region.is_unknown() && inside(w.span, region))
    }

    /// The `nth` (from 0) word `name` inside `region`.
    pub(crate) fn word(&self, region: Span, name: &str, nth: usize) -> Option<Span> {
        self.within(region)
            .filter(|w| !w.punct && w.text == name)
            .nth(nth)
            .map(|w| w.span)
    }

    /// The span of `name` inside `region`, or `region` itself.
    pub(crate) fn name_or(&self, region: Span, name: &str) -> Span {
        self.word(region, name, 0).unwrap_or(region)
    }

    /// The words of the list after `key:` inside `region` (a `choose:` or
    /// `rank_by:` list): the identifiers up to the end of the list.
    pub(crate) fn list_after(&self, region: Span, key: &str) -> Vec<Span> {
        let words: Vec<&Word> = self.within(region).collect();
        let mut out = Vec::new();
        let mut iter = words.iter().enumerate();
        let start = loop {
            match iter.next() {
                Some((i, w)) if !w.punct && w.text == key => {
                    let colon = words.get(i.saturating_add(1));
                    if colon.is_some_and(|c| c.punct && c.text == ":") {
                        break Some(i.saturating_add(2));
                    }
                }
                Some(_) => {}
                None => break None,
            }
        };
        let Some(start) = start else {
            return out;
        };
        let mut expect_name = true;
        for w in words.iter().skip(start) {
            if expect_name && !w.punct {
                out.push(w.span);
                expect_name = false;
            } else if !expect_name && w.punct && w.text == "," {
                expect_name = true;
            } else {
                break;
            }
        }
        out
    }

    /// The word right after `key` followed by `:` inside `region`, for
    /// `visibility: owner`.
    pub(crate) fn value_after(&self, region: Span, key: &str) -> Option<Span> {
        self.list_after(region, key).first().copied()
    }

    /// The span of the property `key` (the key word) inside `region`.
    pub(crate) fn property(&self, region: Span, key: &str) -> Option<Span> {
        let words: Vec<&Word> = self.within(region).collect();
        words.iter().enumerate().find_map(|(i, w)| {
            let colon = words.get(i.saturating_add(1));
            (!w.punct && w.text == key && colon.is_some_and(|c| c.punct && c.text == ":"))
                .then_some(w.span)
        })
    }

    /// From the first word after `key:` to the last word on that line,
    /// inside `region`: the value of a property such as `count: 2 to 4`.
    pub(crate) fn property_value(&self, region: Span, key: &str) -> Option<Span> {
        let key_span = self.property(region, key)?;
        let mut first: Option<Span> = None;
        let mut last: Option<Span> = None;
        for w in self.within(region) {
            if pos(w.span) <= pos(key_span) || w.span.line != key_span.line {
                continue;
            }
            if w.punct && w.text == ":" && first.is_none() {
                continue;
            }
            if w.punct && w.text == "}" {
                break;
            }
            if first.is_none() {
                first = Some(w.span);
            }
            last = Some(w.span);
        }
        Some(first?.to(last?))
    }

    /// The word after the keyword `keyword` inside `region` (the variable
    /// of `for x in`, the name of `let x =`, the target of `deal ... to z`).
    pub(crate) fn after_keyword(&self, region: Span, keyword: &str) -> Option<Span> {
        let words: Vec<&Word> = self.within(region).collect();
        words.iter().enumerate().find_map(|(i, w)| {
            if w.punct || w.text != keyword {
                return None;
            }
            words
                .get(i.saturating_add(1))
                .filter(|n| !n.punct)
                .map(|n| n.span)
        })
    }

    /// The last word after the keyword `keyword` inside `region`.
    pub(crate) fn last_after_keyword(&self, region: Span, keyword: &str) -> Option<Span> {
        let words: Vec<&Word> = self.within(region).collect();
        let at = words.iter().rposition(|w| !w.punct && w.text == keyword)?;
        words
            .get(at.saturating_add(1))
            .filter(|n| !n.punct)
            .map(|n| n.span)
    }

    /// The keyword of a top-level section (`end`, `actions`) at brace depth
    /// 0, in file order.
    pub(crate) fn sections(&self) -> Vec<(String, Span)> {
        let mut depth: u32 = 0;
        let mut out = Vec::new();
        for w in &self.words {
            if w.punct {
                if w.text == Punct::LBrace.as_str() {
                    depth = depth.saturating_add(1);
                } else if w.text == Punct::RBrace.as_str() {
                    depth = depth.saturating_sub(1);
                }
            } else if depth == 0 && SECTION_WORDS.contains(&w.text.as_str()) {
                out.push((w.text.clone(), w.span));
            }
        }
        out
    }

    /// The end of the word or mark just before `span`, if it is on the same
    /// line or any line: the place to start deleting `, take`.
    pub(crate) fn end_of_word_before(&self, span: Span) -> Option<Span> {
        self.words
            .iter()
            .take_while(|w| pos(w.span) < pos(span))
            .filter(|w| !w.punct)
            .last()
            .map(|w| Span::point(w.span.end_line, w.span.end_column))
    }
}

/// The section keywords of section 5.1, in file order.
pub(crate) const SECTION_WORDS: [&str; 15] = [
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
];

#[cfg(test)]
mod tests {
    use super::*;

    // US-104 D-7: names inside a node are found by their tokens.
    #[test]
    fn us104_locates_names() {
        let text = "dsl 0\n\nturn {\n  step main {\n    choose: take, take\n  }\n}\n";
        let loc = Locator::new(text);
        let region = Span::new(4, 3, 6, 4);
        let list = loc.list_after(region, "choose");
        assert_eq!(list, vec![Span::new(5, 13, 5, 17), Span::new(5, 19, 5, 23)]);
        assert_eq!(loc.word(region, "main", 0), Some(Span::new(4, 8, 4, 12)));
        assert_eq!(loc.word(region, "take", 1), Some(Span::new(5, 19, 5, 23)));
        assert_eq!(
            loc.end_of_word_before(Span::new(5, 19, 5, 23)),
            Some(Span::point(5, 17))
        );
        let sections = loc.sections();
        assert_eq!(sections.first().map(|s| s.0.as_str()), Some("turn"));
        assert!(Locator::new("dsl 0\n$").word(region, "x", 0).is_none());
    }
}
