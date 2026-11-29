//! Diagnostics of the parser: a stable code, a message, a location, and a
//! help line with the fix (section 15.1 of the spec, D-7).
//!
//! The parser only builds the data. Rendering it as text in the format of the
//! US-004 brief, with the quoted source line, belongs to `rulesmith check`
//! (US-104).

use serde::{Serialize, Serializer};

use crate::span::Span;

/// Diagnostic codes of the parser, `E1001` to `E1038` (section 15.1).
///
/// A code never changes meaning and a removed code is never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Code {
    /// Unsupported DSL version.
    E1001,
    /// Missing DSL version header.
    E1002,
    /// Unexpected character, or invalid UTF-8.
    E1003,
    /// Unterminated string.
    E1004,
    /// Invalid escape in a string.
    E1005,
    /// Invalid integer literal.
    E1006,
    /// Integer literal too large.
    E1007,
    /// Fraction or exponent.
    E1008,
    /// Uppercase letter or leading `_` in a name.
    E1009,
    /// Unexpected token.
    E1010,
    /// `{` not on the line of its header.
    E1011,
    /// `=` in a condition.
    E1012,
    /// `&&`, `||` or `!`.
    E1013,
    /// `;`.
    E1014,
    /// `elif` or `else` on a new line.
    E1015,
    /// `and` and `or` mixed without parentheses.
    E1016,
    /// Chained comparison.
    E1017,
    /// Keyword used as a name.
    E1018,
    /// Non-ASCII character in a name.
    E1019,
    /// `..` used as a range.
    E1020,
    /// `%` as remainder, or a percentage outside `goals`.
    E1021,
    /// Section out of order.
    E1022,
    /// Duplicate section.
    E1023,
    /// Unknown section.
    E1024,
    /// Duplicate property.
    E1025,
    /// Unknown property for this block.
    E1026,
    /// Missing required property.
    E1027,
    /// Block item out of order.
    E1028,
    /// Malformed or misplaced `@assume`.
    E1029,
    /// Unknown annotation.
    E1030,
    /// Doc comment not followed by a declaration.
    E1031,
    /// Block comment.
    E1032,
    /// `roll` inside an expression.
    E1033,
    /// Empty parentheses after an action name.
    E1034,
    /// More than one item on a line.
    E1035,
    /// Text in an expression.
    E1036,
    /// Name longer than 64 characters.
    E1037,
    /// Expressions or blocks nested too deeply.
    E1038,
}

impl Code {
    /// Every parser code, in ascending order.
    pub const ALL: [Code; 38] = [
        Code::E1001,
        Code::E1002,
        Code::E1003,
        Code::E1004,
        Code::E1005,
        Code::E1006,
        Code::E1007,
        Code::E1008,
        Code::E1009,
        Code::E1010,
        Code::E1011,
        Code::E1012,
        Code::E1013,
        Code::E1014,
        Code::E1015,
        Code::E1016,
        Code::E1017,
        Code::E1018,
        Code::E1019,
        Code::E1020,
        Code::E1021,
        Code::E1022,
        Code::E1023,
        Code::E1024,
        Code::E1025,
        Code::E1026,
        Code::E1027,
        Code::E1028,
        Code::E1029,
        Code::E1030,
        Code::E1031,
        Code::E1032,
        Code::E1033,
        Code::E1034,
        Code::E1035,
        Code::E1036,
        Code::E1037,
        Code::E1038,
    ];

    /// The code as written in diagnostics, for example `"E1001"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Code::E1001 => "E1001",
            Code::E1002 => "E1002",
            Code::E1003 => "E1003",
            Code::E1004 => "E1004",
            Code::E1005 => "E1005",
            Code::E1006 => "E1006",
            Code::E1007 => "E1007",
            Code::E1008 => "E1008",
            Code::E1009 => "E1009",
            Code::E1010 => "E1010",
            Code::E1011 => "E1011",
            Code::E1012 => "E1012",
            Code::E1013 => "E1013",
            Code::E1014 => "E1014",
            Code::E1015 => "E1015",
            Code::E1016 => "E1016",
            Code::E1017 => "E1017",
            Code::E1018 => "E1018",
            Code::E1019 => "E1019",
            Code::E1020 => "E1020",
            Code::E1021 => "E1021",
            Code::E1022 => "E1022",
            Code::E1023 => "E1023",
            Code::E1024 => "E1024",
            Code::E1025 => "E1025",
            Code::E1026 => "E1026",
            Code::E1027 => "E1027",
            Code::E1028 => "E1028",
            Code::E1029 => "E1029",
            Code::E1030 => "E1030",
            Code::E1031 => "E1031",
            Code::E1032 => "E1032",
            Code::E1033 => "E1033",
            Code::E1034 => "E1034",
            Code::E1035 => "E1035",
            Code::E1036 => "E1036",
            Code::E1037 => "E1037",
            Code::E1038 => "E1038",
        }
    }

    /// The meaning of the code, as in the table of section 15.1.
    pub const fn meaning(self) -> &'static str {
        match self {
            Code::E1001 => "unsupported DSL version",
            Code::E1002 => "missing DSL version header",
            Code::E1003 => "unexpected character, or invalid UTF-8",
            Code::E1004 => "unterminated string",
            Code::E1005 => "invalid escape in a string",
            Code::E1006 => {
                "invalid integer literal (leading zero, misplaced `_`, letters after digits)"
            }
            Code::E1007 => "integer literal too large",
            Code::E1008 => "fraction or exponent",
            Code::E1009 => "uppercase letter or leading `_` in a name",
            Code::E1010 => "unexpected token (expected ..., found ...)",
            Code::E1011 => "`{` must be on the same line as its header",
            Code::E1012 => "`=` in a condition",
            Code::E1013 => "`&&`, `||` or `!`",
            Code::E1014 => "`;` is not used",
            Code::E1015 => "`elif`, `elseif`, `elsif`, or `else` on a new line",
            Code::E1016 => "`and` and `or` mixed without parentheses",
            Code::E1017 => "chained comparison",
            Code::E1018 => "keyword used as a name",
            Code::E1019 => "non-ASCII character in a name",
            Code::E1020 => "`..` is not a range",
            Code::E1021 => "`%` as remainder, or percent or `pp` outside `goals`",
            Code::E1022 => "section out of order",
            Code::E1023 => "duplicate section",
            Code::E1024 => "unknown section",
            Code::E1025 => "duplicate property",
            Code::E1026 => "unknown property for this block",
            Code::E1027 => "missing required property (for example `visibility`)",
            Code::E1028 => "block item out of order (for example `cost` before `require`)",
            Code::E1029 => "malformed `@assume`, or `@assume` not directly above an item",
            Code::E1030 => "unknown annotation",
            Code::E1031 => "doc comment not followed by a declaration",
            Code::E1032 => "block comments are not supported",
            Code::E1033 => "`roll` inside an expression",
            Code::E1034 => "empty parentheses after an action name",
            Code::E1035 => "more than one item on a line, or code after `dsl 0`",
            Code::E1036 => "text in an expression",
            Code::E1037 => "name longer than 64 characters",
            Code::E1038 => "expressions or blocks nested more than 64 levels deep",
        }
    }

    /// `true` for the codes after which the parser reads nothing else,
    /// because the rest of the file may be in another grammar (section 3.2).
    pub const fn stops_the_parser(self) -> bool {
        matches!(self, Code::E1001 | Code::E1002)
    }
}

impl core::fmt::Display for Code {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for Code {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// One parser error.
///
/// Messages start lowercase, have no final period and put names in
/// backticks (section 15). `label` is the short text shown under the
/// marked source; `help` is the `= help:` line with the fix.
#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    /// Stable code, `E1xxx`.
    pub code: Code,
    /// What is wrong.
    pub message: String,
    /// Where it is.
    pub span: Span,
    /// Text for the marked part of the source, if any.
    pub label: Option<String>,
    /// How to fix it, if the parser knows.
    pub help: Option<String>,
}

impl Diagnostic {
    /// A diagnostic without label or help.
    pub fn new(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            span,
            label: None,
            help: None,
        }
    }

    /// Adds the help line.
    #[must_use]
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Adds the label under the marked source.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// Compares everything, the position of the span included (spans alone
/// compare equal, see [`Span`]).
impl PartialEq for Diagnostic {
    fn eq(&self, other: &Diagnostic) -> bool {
        self.code == other.code
            && self.message == other.message
            && self.span.same_place(&other.span)
            && self.label == other.label
            && self.help == other.help
    }
}

impl Eq for Diagnostic {}

impl core::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "error[{}]: {} at {}:{}",
            self.code, self.message, self.span.line, self.span.column
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Code;

    // US-102 D-7: codes are unique, ascending and in the parser range.
    #[test]
    fn codes_are_unique_ascending_and_in_the_parser_range() {
        let names: Vec<&str> = Code::ALL.iter().map(|c| c.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(names, sorted);
        assert!(names.iter().all(|n| n.starts_with("E10")));
        assert_eq!(names.first(), Some(&"E1001"));
        assert_eq!(names.last(), Some(&"E1038"));
        assert!(Code::E1001.stops_the_parser());
        assert!(Code::E1002.stops_the_parser());
        assert!(!Code::E1003.stops_the_parser());
    }
}
