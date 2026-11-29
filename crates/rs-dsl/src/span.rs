//! Source locations.

use serde::{Deserialize, Serialize};

/// A region of the source file.
///
/// Lines and columns count from 1; columns count Unicode scalar values (the
/// US-004 brief, section 1 of the spec). The end is exclusive. A span of
/// all zeros is *unknown*: an AST read from JSON without spans has them.
///
/// Spans never take part in AST equality (section 13.1 of the spec: two
/// ASTs are equal when they are equal after removing every `span`), so
/// `==` on two spans is always `true`. Compare positions with
/// [`Span::same_place`].
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Span {
    /// First line, from 1.
    pub line: u32,
    /// First column, from 1.
    pub column: u32,
    /// Line of the end.
    pub end_line: u32,
    /// Column just after the last character.
    pub end_column: u32,
}

impl Span {
    /// A span from `line:column` to `end_line:end_column` (exclusive).
    pub const fn new(line: u32, column: u32, end_line: u32, end_column: u32) -> Self {
        Self {
            line,
            column,
            end_line,
            end_column,
        }
    }

    /// An empty span at `line:column`.
    pub const fn point(line: u32, column: u32) -> Self {
        Self::new(line, column, line, column)
    }

    /// `true` for the unknown span (all zeros), which is not serialised.
    pub const fn is_unknown(&self) -> bool {
        self.line == 0
    }

    /// From the start of `self` to the end of `end`.
    #[must_use]
    pub const fn to(self, end: Span) -> Span {
        Span::new(self.line, self.column, end.end_line, end.end_column)
    }

    /// The empty span at the start of `self`.
    #[must_use]
    pub const fn start(self) -> Span {
        Span::point(self.line, self.column)
    }

    /// `true` when both spans cover exactly the same region.
    pub const fn same_place(&self, other: &Span) -> bool {
        self.line == other.line
            && self.column == other.column
            && self.end_line == other.end_line
            && self.end_column == other.end_column
    }
}

/// Spans are ignored by AST equality (section 13.1), see [`Span`].
impl PartialEq for Span {
    fn eq(&self, _other: &Span) -> bool {
        true
    }
}

impl Eq for Span {}

#[cfg(test)]
mod tests {
    use super::Span;

    // US-102 D-5: spans do not take part in AST equality (spec 13.1).
    #[test]
    fn spans_compare_equal_but_same_place_tells_them_apart() {
        let a = Span::new(1, 2, 1, 5);
        let b = Span::new(3, 1, 3, 2);
        assert_eq!(a, b);
        assert!(!a.same_place(&b));
        assert!(a.same_place(&Span::new(1, 2, 1, 5)));
        assert!(a.to(b).same_place(&Span::new(1, 2, 3, 2)));
        assert!(Span::default().is_unknown());
        assert!(!a.is_unknown());
    }
}
