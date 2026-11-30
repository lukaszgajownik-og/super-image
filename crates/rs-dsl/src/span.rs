//! Source locations.

use core::ops::Deref;

use serde::{Deserialize, Serialize};

/// A region of the source file.
///
/// Lines and columns count from 1; columns count Unicode scalar values (the
/// US-004 brief, section 1 of the spec). The end is exclusive. A span of
/// all zeros is *unknown*: an AST read from JSON without spans has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

    /// `true` when both spans cover exactly the same region (the same as
    /// `==`; kept for code that compares [`NodeSpan`]s, which `==` ignores).
    pub const fn same_place(&self, other: &Span) -> bool {
        self.line == other.line
            && self.column == other.column
            && self.end_line == other.end_line
            && self.end_column == other.end_column
    }
}

/// The span of an AST node.
///
/// Spans never take part in AST equality (section 13.1 of the spec: two
/// ASTs are equal when they are equal after removing every `span`), so `==`
/// on two node spans is always `true`. It dereferences to its [`Span`];
/// compare positions with [`Span::same_place`] or [`NodeSpan::get`].
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeSpan(pub Span);

impl NodeSpan {
    /// The span itself.
    pub const fn get(self) -> Span {
        self.0
    }

    /// `true` for the unknown span, which is not serialised.
    pub const fn is_unknown(&self) -> bool {
        self.0.is_unknown()
    }
}

impl From<Span> for NodeSpan {
    fn from(span: Span) -> Self {
        Self(span)
    }
}

impl Deref for NodeSpan {
    type Target = Span;

    fn deref(&self) -> &Span {
        &self.0
    }
}

/// Node spans are ignored by AST equality (section 13.1).
impl PartialEq for NodeSpan {
    fn eq(&self, _other: &NodeSpan) -> bool {
        true
    }
}

impl Eq for NodeSpan {}

#[cfg(test)]
mod tests {
    use super::{NodeSpan, Span};

    // US-102 D-5: node spans do not take part in AST equality (spec 13.1),
    // plain spans do.
    #[test]
    fn node_spans_compare_equal_plain_spans_do_not() {
        let a = Span::new(1, 2, 1, 5);
        let b = Span::new(3, 1, 3, 2);
        assert_ne!(a, b);
        assert_eq!(NodeSpan(a), NodeSpan(b));
        assert!(!NodeSpan(a).same_place(&b));
        assert!(a.same_place(&Span::new(1, 2, 1, 5)));
        assert!(a.to(b).same_place(&Span::new(1, 2, 3, 2)));
        assert!(Span::default().is_unknown());
        assert!(NodeSpan::default().is_unknown());
        assert_eq!(NodeSpan::from(a).get(), a);
    }
}
