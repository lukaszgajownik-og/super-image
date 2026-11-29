//! Diagnostics: one shape for CLI errors now, DSL errors (US-104) and rule
//! errors (US-111) later, rendered as text in the style of rustc or as JSON.
//!
//! ```text
//! error[E0003]: `rulesmith fuzz` is not implemented yet
//!   = note: planned for milestone M3a
//!   = help: run `rulesmith --help` to see all commands
//! ```
//!
//! The quoted source line with carets under `-->` is added by US-104; this
//! module renders only the `-->` line for a diagnostic with a location.

use serde::Serialize;

use crate::codes::{self, Code};
use crate::color::{Style, paint};

/// How serious a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Stops the command.
    Error,
    /// Worth a look, does not change the exit code.
    Warning,
    /// Extra information.
    Note,
}

impl Severity {
    /// `error`, `warning` or `note`.
    pub const fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }

    const fn style(self) -> Style {
        match self {
            Severity::Error => Style::Error,
            Severity::Warning => Style::Warning,
            Severity::Note => Style::Note,
        }
    }
}

/// A span in a file. Lines and columns count from 1, columns in Unicode
/// characters; the end is exclusive.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Location {
    /// Path as the user gave it.
    pub file: String,
    /// First line.
    pub line: u32,
    /// First column.
    pub column: u32,
    /// Line of the end.
    pub end_line: u32,
    /// Column just after the span.
    pub end_column: u32,
}

/// A fix that can be applied mechanically.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Suggestion {
    /// What to replace.
    pub location: Location,
    /// The replacement text.
    pub replacement: String,
}

/// One error, warning or note.
///
/// The JSON form has every key, with `null` or `[]` when empty.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Diagnostic {
    /// `error`, `warning` or `note`.
    pub severity: Severity,
    /// Stable code, e.g. `E0003`.
    pub code: Code,
    /// Lower case, no final period, names in backticks.
    pub message: String,
    /// Where in a file, `None` for CLI errors.
    pub location: Option<Location>,
    /// Text next to the carets.
    pub label: Option<String>,
    /// `= note:` lines.
    pub notes: Vec<String>,
    /// `= help:` line, an imperative sentence.
    pub help: Option<String>,
    /// Machine-applicable fix.
    pub suggestion: Option<Suggestion>,
}

impl Diagnostic {
    /// A diagnostic with only a severity, a code and a message.
    pub fn new(severity: Severity, code: Code, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            severity,
            code,
            message: message.into(),
            location: None,
            label: None,
            notes: Vec::new(),
            help: None,
            suggestion: None,
        }
    }

    /// An error diagnostic.
    pub fn error(code: Code, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(Severity::Error, code, message)
    }

    /// Adds a `= note:` line.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    /// Sets the `= help:` line.
    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Diagnostic {
        self.help = Some(help.into());
        self
    }

    /// Sets the location.
    #[must_use]
    pub fn with_location(mut self, location: Location) -> Diagnostic {
        self.location = Some(location);
        self
    }

    /// `E9001`: a bug in Rulesmith, not in the rules or the command.
    pub fn internal(description: impl AsRef<str>) -> Diagnostic {
        Diagnostic::error(
            codes::INTERNAL,
            format!("internal error: {}", description.as_ref()),
        )
        .with_note(format!(
            "this is a bug in rulesmith {}, not in your rules or command",
            crate::VERSION
        ))
        .with_help(INTERNAL_HELP)
    }

    /// The text form, ending with a newline.
    ///
    /// Control characters in the texts (which may echo the user's input,
    /// e.g. an unknown command) are escaped, so the output cannot carry
    /// terminal escape sequences. Only the line breaks of a multi-line note
    /// are kept.
    pub fn render(&self, color: bool) -> String {
        let mut out = String::new();
        let head = format!("{}[{}]", self.severity.name(), self.code);
        out.push_str(&paint(&head, self.severity.style(), color));
        out.push_str(": ");
        out.push_str(&escape_controls(&self.message));
        out.push('\n');
        if let Some(loc) = &self.location {
            out.push_str(&format!(
                "  --> {}:{}:{}\n",
                escape_controls(&loc.file),
                loc.line,
                loc.column
            ));
        }
        for note in &self.notes {
            push_tail_line(&mut out, "note", note, color);
        }
        if let Some(help) = &self.help {
            push_tail_line(&mut out, "help", help, color);
        }
        out
    }
}

/// `  = note: text`; continuation lines of a multi-line text are indented
/// under the first one.
fn push_tail_line(out: &mut String, kind: &str, text: &str, color: bool) {
    let prefix_width = "  = ".len() + kind.len() + ": ".len();
    out.push_str("  = ");
    out.push_str(&paint(kind, Style::Note, color));
    out.push_str(": ");
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push('\n');
            if !line.is_empty() {
                out.push_str(&" ".repeat(prefix_width));
            }
        }
        out.push_str(&escape_controls(line));
    }
    out.push('\n');
}

/// `help` of `E9001`.
const INTERNAL_HELP: &str = "rerun with `--verbose`, then report the command and its output";

/// `text` with every control character written as a Rust escape (`\u{1b}`,
/// `\n`, `\t`), for text output.
pub fn escape_controls(text: &str) -> String {
    if !text.chars().any(char::is_control) {
        return text.to_owned();
    }
    text.chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// Several diagnostics as text: separated by an empty line and, when there is
/// more than one, followed by a summary such as
/// `error: 2 errors, 1 warning in games/nim/nim.rsm`.
pub fn render_all(diagnostics: &[Diagnostic], file: Option<&str>, color: bool) -> String {
    let parts: Vec<String> = diagnostics.iter().map(|d| d.render(color)).collect();
    let mut out = parts.join("\n");
    if diagnostics.len() > 1 {
        out.push('\n');
        out.push_str(&summary(diagnostics, file, color));
    }
    out
}

/// The closing line of [`render_all`].
pub fn summary(diagnostics: &[Diagnostic], file: Option<&str>, color: bool) -> String {
    let count = |s: Severity| diagnostics.iter().filter(|d| d.severity == s).count();
    let (errors, warnings, notes) = (
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Note),
    );
    let severity = if errors > 0 {
        Severity::Error
    } else if warnings > 0 {
        Severity::Warning
    } else {
        Severity::Note
    };
    let mut counts = Vec::new();
    for (n, word) in [(errors, "error"), (warnings, "warning")] {
        if n > 0 {
            counts.push(plural(n, word));
        }
    }
    if counts.is_empty() {
        counts.push(plural(notes, "note"));
    }
    let mut out = paint(severity.name(), severity.style(), color);
    out.push_str(": ");
    out.push_str(&counts.join(", "));
    if let Some(file) = file {
        out.push_str(" in ");
        out.push_str(file);
    }
    out.push('\n');
    out
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn not_implemented() -> Diagnostic {
        Diagnostic::error(
            codes::NOT_IMPLEMENTED,
            "`rulesmith fuzz` is not implemented yet",
        )
        .with_note("planned for milestone M3a")
        .with_help("run `rulesmith --help` to see all commands")
    }

    // US-004 D-7: header, notes, help.
    #[test]
    fn us004_renders_cli_diagnostic() {
        assert_eq!(
            not_implemented().render(false),
            "error[E0003]: `rulesmith fuzz` is not implemented yet\n  \
             = note: planned for milestone M3a\n  \
             = help: run `rulesmith --help` to see all commands\n"
        );
    }

    // US-004: color only on the severity and the note/help labels; the text
    // without escapes is identical.
    #[test]
    fn us004_color_is_decoration_only() {
        let colored = not_implemented().render(true);
        assert!(colored.starts_with("\x1b[1;31merror[E0003]\x1b[0m: "));
        assert!(colored.contains("= \x1b[36mnote\x1b[0m: "));
        assert!(colored.contains("= \x1b[36mhelp\x1b[0m: "));
        let stripped = colored
            .replace("\x1b[1;31m", "")
            .replace("\x1b[36m", "")
            .replace("\x1b[0m", "");
        assert_eq!(stripped, not_implemented().render(false));
    }

    // US-004: the JSON object has every key, also the empty ones.
    #[test]
    fn us004_json_shape() {
        let json = serde_json::to_string(&not_implemented()).unwrap_or_default();
        assert_eq!(
            json,
            "{\"severity\":\"error\",\"code\":\"E0003\",\
             \"message\":\"`rulesmith fuzz` is not implemented yet\",\
             \"location\":null,\"label\":null,\
             \"notes\":[\"planned for milestone M3a\"],\
             \"help\":\"run `rulesmith --help` to see all commands\",\
             \"suggestion\":null}"
        );
    }

    // US-004: location keys for US-104.
    #[test]
    fn us004_location_json_and_arrow() {
        let loc = Location {
            file: "games/nim/nim.rsm".into(),
            line: 66,
            column: 39,
            end_line: 66,
            end_column: 45,
        };
        let d = Diagnostic::error(Code::error(2003), "unknown zone `taknen`").with_location(loc);
        assert!(
            d.render(false)
                .contains("\n  --> games/nim/nim.rsm:66:39\n")
        );
        let json = serde_json::to_string(&d).unwrap_or_default();
        assert!(json.contains(
            "\"location\":{\"file\":\"games/nim/nim.rsm\",\"line\":66,\
             \"column\":39,\"end_line\":66,\"end_column\":45}"
        ));
    }

    // US-004: internal error text of the brief.
    #[test]
    fn us004_internal_error() {
        let d = Diagnostic::internal("registry has no entry for command `check`");
        assert_eq!(
            d.render(false),
            format!(
                "error[E9001]: internal error: registry has no entry for command `check`\n  \
                 = note: this is a bug in rulesmith {}, not in your rules or command\n  \
                 = help: rerun with `--verbose`, then report the command and its output\n",
                crate::VERSION
            )
        );
    }

    // US-004: echoed user text cannot inject terminal escape sequences.
    #[test]
    fn us004_control_characters_are_escaped() {
        let d = Diagnostic::error(codes::UNKNOWN_COMMAND, "unknown command `\u{1b}[31mx\n`")
            .with_help("did you mean `\t`?");
        let text = d.render(false);
        assert!(!text.contains('\u{1b}'));
        assert!(text.contains("unknown command `\\u{1b}[31mx\\n`\n"));
        assert!(text.contains("did you mean `\\t`?"));
        // JSON keeps the text as it is; the JSON encoder escapes it.
        let json = serde_json::to_string(&d).unwrap_or_default();
        assert!(json.contains("\\u001b[31mx\\n"));
    }

    // US-004: every line of E9001 fits in 80 columns.
    #[test]
    fn us004_internal_error_fits_80_columns() {
        for line in Diagnostic::internal("x").render(false).lines() {
            assert!(line.chars().count() <= 80, "{line}");
        }
    }

    // US-004: multi-line notes stay aligned.
    #[test]
    fn us004_multiline_note() {
        let d = Diagnostic::internal("boom").with_note("backtrace:\n  0: main\n  1: start");
        assert!(
            d.render(false)
                .contains("  = note: backtrace:\n            0: main\n            1: start\n")
        );
    }

    // US-004: several diagnostics, blank line between them, summary at the end.
    #[test]
    fn us004_render_all_with_summary() {
        let w = Diagnostic::new(
            Severity::Warning,
            Code::warning(2101),
            "unexplained assumption",
        );
        let all = [not_implemented(), not_implemented(), w];
        let text = render_all(&all, Some("games/nim/nim.rsm"), false);
        assert!(text.contains("all commands\n\nerror[E0003]"));
        assert!(text.ends_with("\nerror: 2 errors, 1 warning in games/nim/nim.rsm\n"));
        assert_eq!(
            render_all(&all[..1], None, false),
            not_implemented().render(false)
        );
    }
}
