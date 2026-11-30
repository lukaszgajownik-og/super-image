//! Diagnostics of the parser and the validator: a stable code, a message, a
//! location, and a help line with the fix (sections 15.1 and 15.2 of the
//! spec, D-7).
//!
//! The core only builds the data. Rendering it as text in the format of the
//! US-004 and US-104 briefs, with the quoted source line, belongs to
//! `rulesmith check`.

use serde::{Serialize, Serializer};

use crate::span::Span;

/// Diagnostic codes of the parser, `E1001` to `E1038` and `E1042` (section 15.1).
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
    /// Blocks or expressions nested more than 20 levels deep.
    E1038,
    /// A construct of DSL 0 this version does not read yet (US-207 constructs before US-208).
    E1042,
    /// Missing required section.
    E2001,
    /// Unknown name.
    E2002,
    /// Unknown zone.
    E2003,
    /// Unknown action.
    E2004,
    /// Unknown type.
    E2005,
    /// Duplicate name, or a predeclared name declared again.
    E2006,
    /// Local name hides another name.
    E2007,
    /// Type mismatch.
    E2008,
    /// Wrong arguments or key.
    E2009,
    /// Unknown or ambiguous field.
    E2010,
    /// `owner` visibility without `per player`.
    E2011,
    /// `actor` is not available here.
    E2012,
    /// Not a constant expression.
    E2013,
    /// Empty range, default outside its range, or a bound too large.
    E2014,
    /// Ambiguous move or deal from an unordered zone.
    E2015,
    /// Operation needs an ordered zone.
    E2016,
    /// Zone has no source.
    E2017,
    /// Action is never offered in any step.
    E2018,
    /// No end condition.
    E2019,
    /// Assignment target is not a counter.
    E2020,
    /// Statement not allowed in this block.
    E2021,
    /// `deal` target is not a `per player` zone.
    E2022,
    /// Invalid `start` zone.
    E2023,
    /// Action listed twice in one step.
    E2024,
    /// `rank_by` entry is not a `per player` counter.
    E2025,
    /// `by_score` without `scoring`.
    E2026,
    /// Invalid `per` key type.
    E2027,
    /// Action has too many parameter combinations.
    E2028,
    /// Invalid player count.
    E2029,
    /// Duplicate assumption id.
    E2030,
    /// Invalid edge.
    E2031,
    /// Invalid grid size.
    E2032,
    /// Too many components.
    E2033,
    /// Negative `copies`.
    E2034,
    /// Unknown parameter in override.
    E2035,
    /// Parameter override of the wrong type or out of range.
    E2036,
    /// Player count not allowed by `players`.
    E2037,
    /// `emptied` needs a fixed zone instance.
    E2038,
    /// `deal` source is an instance of its target zone.
    E2039,
    /// Unresolved assumption.
    W2101,
    /// Unused declaration.
    W2102,
    /// Condition is always false, the action can never be legal.
    W2103,
}

impl Code {
    /// Every parser code (section 15.1), in ascending order.
    pub const ALL: [Code; 39] = [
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
        Code::E1042,
    ];

    /// Every validation code of section 15.2 that this crate knows, in
    /// ascending order: the checks of US-104, the overrides of US-105
    /// (`E2035` - `E2037`) and the warnings. The codes of the US-207
    /// constructs (`E2040` - `E2047`) come with US-208.
    pub const VALIDATION: [Code; 42] = [
        Code::E2001,
        Code::E2002,
        Code::E2003,
        Code::E2004,
        Code::E2005,
        Code::E2006,
        Code::E2007,
        Code::E2008,
        Code::E2009,
        Code::E2010,
        Code::E2011,
        Code::E2012,
        Code::E2013,
        Code::E2014,
        Code::E2015,
        Code::E2016,
        Code::E2017,
        Code::E2018,
        Code::E2019,
        Code::E2020,
        Code::E2021,
        Code::E2022,
        Code::E2023,
        Code::E2024,
        Code::E2025,
        Code::E2026,
        Code::E2027,
        Code::E2028,
        Code::E2029,
        Code::E2030,
        Code::E2031,
        Code::E2032,
        Code::E2033,
        Code::E2034,
        Code::E2035,
        Code::E2036,
        Code::E2037,
        Code::E2038,
        Code::E2039,
        Code::W2101,
        Code::W2102,
        Code::W2103,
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
            Code::E1042 => "E1042",
            Code::E2001 => "E2001",
            Code::E2002 => "E2002",
            Code::E2003 => "E2003",
            Code::E2004 => "E2004",
            Code::E2005 => "E2005",
            Code::E2006 => "E2006",
            Code::E2007 => "E2007",
            Code::E2008 => "E2008",
            Code::E2009 => "E2009",
            Code::E2010 => "E2010",
            Code::E2011 => "E2011",
            Code::E2012 => "E2012",
            Code::E2013 => "E2013",
            Code::E2014 => "E2014",
            Code::E2015 => "E2015",
            Code::E2016 => "E2016",
            Code::E2017 => "E2017",
            Code::E2018 => "E2018",
            Code::E2019 => "E2019",
            Code::E2020 => "E2020",
            Code::E2021 => "E2021",
            Code::E2022 => "E2022",
            Code::E2023 => "E2023",
            Code::E2024 => "E2024",
            Code::E2025 => "E2025",
            Code::E2026 => "E2026",
            Code::E2027 => "E2027",
            Code::E2028 => "E2028",
            Code::E2029 => "E2029",
            Code::E2030 => "E2030",
            Code::E2031 => "E2031",
            Code::E2032 => "E2032",
            Code::E2033 => "E2033",
            Code::E2034 => "E2034",
            Code::E2035 => "E2035",
            Code::E2036 => "E2036",
            Code::E2037 => "E2037",
            Code::E2038 => "E2038",
            Code::E2039 => "E2039",
            Code::W2101 => "W2101",
            Code::W2102 => "W2102",
            Code::W2103 => "W2103",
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
            Code::E1031 => "doc comment not followed by a declaration, or after code",
            Code::E1032 => "block comments are not supported",
            Code::E1033 => "`roll` inside an expression",
            Code::E1034 => "empty parentheses after an action or procedure name, also in `do`",
            Code::E1035 => "more than one item on a line, or code after `dsl 0`",
            Code::E1036 => "text in an expression",
            Code::E1037 => "name longer than 64 characters",
            Code::E1038 => "blocks or expressions nested more than 20 levels deep (section 4.4)",
            Code::E1042 => "a construct of DSL 0 that this version of rulesmith does not read yet",
            Code::E2001 => "missing required section",
            Code::E2002 => "unknown name",
            Code::E2003 => "unknown zone",
            Code::E2004 => "unknown action",
            Code::E2005 => "unknown type",
            Code::E2006 => "duplicate name, or a predeclared name declared again",
            Code::E2007 => "local name hides another name",
            Code::E2008 => "type mismatch",
            Code::E2009 => "wrong arguments or key",
            Code::E2010 => "unknown or ambiguous field",
            Code::E2011 => "`owner` visibility without `per player`",
            Code::E2012 => "`actor` is not available here",
            Code::E2013 => "not a constant expression",
            Code::E2014 => "empty range, default outside its range, or a bound beyond ±(2^53 − 1)",
            Code::E2015 => "ambiguous move or deal from an unordered zone",
            Code::E2016 => "operation needs an ordered zone",
            Code::E2017 => "zone has no source",
            Code::E2018 => "action is never offered in any step",
            Code::E2019 => "no end condition",
            Code::E2020 => "assignment target is not a counter",
            Code::E2021 => "statement not allowed in this block",
            Code::E2022 => "`deal` target is not a `per player` zone",
            Code::E2023 => "invalid `start` zone",
            Code::E2024 => "action listed twice in one step",
            Code::E2025 => "`rank_by` entry is not a `per player` counter",
            Code::E2026 => "`by_score` without `scoring`",
            Code::E2027 => "invalid `per` key type",
            Code::E2028 => "action has too many parameter combinations",
            Code::E2029 => "invalid player count",
            Code::E2030 => "duplicate assumption id",
            Code::E2031 => "invalid edge",
            Code::E2032 => "invalid grid size",
            Code::E2033 => "too many components",
            Code::E2034 => "negative `copies`",
            Code::E2035 => "unknown parameter in override",
            Code::E2036 => "parameter override of the wrong type or out of range",
            Code::E2037 => "player count not allowed by `players`",
            Code::E2038 => "`emptied` needs a fixed zone instance",
            Code::E2039 => "`deal` source is an instance of its target zone",
            Code::W2101 => "unresolved assumption",
            Code::W2102 => "unused declaration",
            Code::W2103 => "condition is always false, the action can never be legal",
        }
    }

    /// `true` for the codes after which the parser reads nothing else,
    /// because the rest of the file may be in another grammar (section 3.2).
    pub const fn stops_the_parser(self) -> bool {
        matches!(self, Code::E1001 | Code::E1002)
    }

    /// `true` for the codes after which `check` reports nothing else: an
    /// unknown version, a missing header and a file that is not UTF-8
    /// (section 3.2, US-104 brief section 5).
    pub const fn stops_everything(self) -> bool {
        matches!(self, Code::E1001 | Code::E1002 | Code::E1003)
    }

    /// `Warning` for the `W` codes, `Error` for every other code.
    pub const fn severity(self) -> Severity {
        match self {
            Code::W2101 | Code::W2102 | Code::W2103 => Severity::Warning,
            _ => Severity::Error,
        }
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

/// How serious a diagnostic is: errors make `check` fail (exit code 3),
/// warnings do not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// An error, `E` code.
    Error,
    /// A warning, `W` code.
    Warning,
}

/// A fix that can be applied mechanically: replace the text of `span` with
/// `replacement`. An empty span inserts, an empty replacement deletes
/// (US-104 brief, section 8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    /// What to replace; it may differ from the span of the diagnostic.
    pub span: Span,
    /// The new text, possibly with line breaks.
    pub replacement: String,
}

/// The parts of a diagnostic that most diagnostics do not have: notes, a
/// fix and the places merged into it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Details {
    /// Context lines (`= note:`), in order.
    pub notes: Vec<String>,
    /// A certain fix, if there is one.
    pub suggestion: Option<Suggestion>,
    /// Other places of the same error, merged into this one.
    pub related: Vec<Span>,
    /// What the parser knew about its error, for `check` to build a fix
    /// from (not part of the output).
    #[serde(skip)]
    pub(crate) hint: Option<Hint>,
}

/// Structural facts of a parser error that decide whether a fix is
/// certain (US-104 brief, section 7). The parser sets them where it knows
/// them; `check` never reads them out of message texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hint {
    /// Exactly one punctuation mark was expected where the token of the
    /// span stands.
    Expected {
        /// The mark, `:`, `,`, `)`, `}`, ...
        punct: &'static str,
        /// The token found is the end of the file.
        at_eof: bool,
        /// The token found is the end of a line.
        at_eol: bool,
    },
    /// The file ends inside a multi-line block.
    UnclosedBlock,
    /// `elif`, `elsif` or `elseif` right after the `}` of an `if` branch.
    ElifAfterBrace,
    /// `else` on the line after the `}` of an `if` branch.
    ElseOnNewLine,
    /// The nesting limit was reached by a chain of binary operators.
    OperatorChain,
}

/// One error or warning of the parser or the validator.
///
/// Messages start lowercase, have no final period and put names in
/// backticks (section 15). `label` is the short text shown under the
/// marked source; the [`Details`] hold notes with context that the quote
/// does not show, a fix (`suggestion`) only when it is certain, and the
/// other places of the same error after `check` merged repeated
/// diagnostics. They are boxed, so that results carrying a diagnostic stay
/// small.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable code, `E1xxx`, `E2xxx` or `W2xxx`.
    pub code: Code,
    /// What is wrong.
    pub message: String,
    /// Where it is.
    pub span: Span,
    /// Text for the marked part of the source, if any.
    pub label: Option<String>,
    /// How to fix it, if the tool knows.
    pub help: Option<String>,
    details: Option<Box<Details>>,
}

impl Serialize for Diagnostic {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("Diagnostic", 8)?;
        s.serialize_field("code", &self.code)?;
        s.serialize_field("message", &self.message)?;
        s.serialize_field("span", &self.span)?;
        s.serialize_field("label", &self.label)?;
        s.serialize_field("help", &self.help)?;
        s.serialize_field("notes", self.notes())?;
        s.serialize_field("suggestion", &self.suggestion())?;
        s.serialize_field("related", self.related())?;
        s.end()
    }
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
            details: None,
        }
    }

    /// The severity of its code.
    pub const fn severity(&self) -> Severity {
        self.code.severity()
    }

    /// The `= note:` lines.
    pub fn notes(&self) -> &[String] {
        self.details.as_ref().map_or(&[], |d| d.notes.as_slice())
    }

    /// The certain fix, if there is one.
    pub fn suggestion(&self) -> Option<&Suggestion> {
        self.details.as_ref().and_then(|d| d.suggestion.as_ref())
    }

    /// The other places of the same error.
    pub fn related(&self) -> &[Span] {
        self.details.as_ref().map_or(&[], |d| d.related.as_slice())
    }

    /// The notes, fix and related places, to change them.
    pub fn details_mut(&mut self) -> &mut Details {
        self.details.get_or_insert_with(Box::default)
    }

    /// Adds a note.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.details_mut().notes.push(note.into());
        self
    }

    /// Records what the parser knows about the error.
    #[must_use]
    pub(crate) fn hint(mut self, hint: Hint) -> Self {
        self.details_mut().hint = Some(hint);
        self
    }

    /// The parser's facts about the error, if any.
    pub(crate) fn hint_of(&self) -> Option<Hint> {
        self.details.as_ref().and_then(|d| d.hint)
    }

    /// Sets the certain fix.
    #[must_use]
    pub fn suggest(mut self, span: Span, replacement: impl Into<String>) -> Self {
        self.details_mut().suggestion = Some(Suggestion {
            span,
            replacement: replacement.into(),
        });
        self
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

impl core::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let level = match self.severity() {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(
            f,
            "{level}[{}]: {} at {}:{}",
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
        assert_eq!(names.last(), Some(&"E1042"));
        assert!(Code::E1001.stops_the_parser());
        assert!(Code::E1002.stops_the_parser());
        assert!(!Code::E1003.stops_the_parser());
    }

    // US-104 D-7: validation codes are unique, ascending, in the validation
    // range, and only the `W` codes are warnings.
    #[test]
    fn us104_validation_codes() {
        let names: Vec<&str> = Code::VALIDATION.iter().map(|c| c.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(names, sorted);
        for code in Code::VALIDATION {
            assert!(code.as_str().starts_with("E2") || code.as_str().starts_with("W2"));
            assert_eq!(
                code.severity() == super::Severity::Warning,
                code.as_str().starts_with('W')
            );
            assert!(!code.meaning().is_empty());
        }
        for code in Code::ALL {
            assert_eq!(code.severity(), super::Severity::Error);
        }
        assert!(Code::E1003.stops_everything());
        assert!(!Code::E1010.stops_everything());
    }
}
