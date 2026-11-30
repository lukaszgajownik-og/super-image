//! Diagnostics: one shape for CLI errors, DSL errors (US-104) and rule
//! errors (US-111), rendered as text in the style of rustc or as JSON.
//!
//! ```text
//! error[E0003]: `rulesmith fuzz` is not implemented yet
//!   = note: planned for milestone M3a
//!   = help: run `rulesmith --help` to see all commands
//! ```
//!
//! A diagnostic with a location in a file whose text is known is rendered
//! with the quoted source and carets (US-104 brief, section 6):
//!
//! ```text
//! error[E2003]: unknown zone `taknen`
//!   --> games/nim/nim.rsm:71:39
//!    |
//! 71 |       move amount from heap(which) to taknen
//!    |                                       ^^^^^^ no zone with this name
//!    |
//!    = help: did you mean `taken`? (declared at line 47)
//! ```

use serde::Serialize;

use crate::codes::{self, Code};
use crate::color::{Style, paint};
use crate::source::{Source, Unit};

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

impl Location {
    /// The location of a span of the DSL in `file`.
    pub fn of_span(file: &str, span: rs_dsl::Span) -> Location {
        Location {
            file: file.to_owned(),
            line: span.line,
            column: span.column,
            end_line: span.end_line,
            end_column: span.end_column,
        }
    }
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
/// The JSON form has every key, with `null` or `[]` when empty. `related`
/// (US-104) lists the other places of a diagnostic that `check` merged
/// from repeated ones; it is a backward compatible extension of the US-004
/// shape.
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
    /// Other places of the same diagnostic.
    pub related: Vec<Location>,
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
            related: Vec::new(),
        }
    }

    /// An error diagnostic.
    pub fn error(code: Code, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(Severity::Error, code, message)
    }

    /// A diagnostic of the DSL (parser or validator) in `file`.
    pub fn from_dsl(d: &rs_dsl::Diagnostic, file: &str) -> Diagnostic {
        let severity = match d.severity() {
            rs_dsl::Severity::Error => Severity::Error,
            rs_dsl::Severity::Warning => Severity::Warning,
        };
        Diagnostic {
            severity,
            code: codes::from_dsl(d.code),
            message: d.message.clone(),
            location: Some(Location::of_span(file, d.span)),
            label: d.label.clone(),
            notes: d.notes().to_vec(),
            help: d.help.clone(),
            suggestion: d.suggestion().map(|s| Suggestion {
                location: Location::of_span(file, s.span),
                replacement: s.replacement.clone(),
            }),
            related: d
                .related()
                .iter()
                .map(|s| Location::of_span(file, *s))
                .collect(),
        }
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
        self.render_with(None, color)
    }

    /// The text form with the quoted source, when the diagnostic has a
    /// location and `source` is the text of its file.
    pub fn render_with(&self, source: Option<&Source>, color: bool) -> String {
        let mut out = String::new();
        let head = format!("{}[{}]", self.severity.name(), self.code);
        out.push_str(&paint(&head, self.severity.style(), color));
        out.push_str(": ");
        out.push_str(&escape_controls(&self.message));
        out.push('\n');
        let (Some(loc), Some(source)) = (&self.location, source) else {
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
            return out;
        };
        let quote = quote(
            loc,
            source,
            self.label.as_deref(),
            self.severity.style(),
            color,
        );
        let width = gutter_width(quote.max_line);
        let pad = " ".repeat(width);
        let bar = paint("|", Style::Gutter, color);
        out.push_str(&format!(
            "{pad}{} {}:{}:{}\n",
            paint("-->", Style::Gutter, color),
            escape_controls(&loc.file),
            loc.line,
            loc.column
        ));
        out.push_str(&format!("{pad} {bar}\n"));
        let has_tail = !self.notes.is_empty() || self.help.is_some();
        for row in &quote.rows {
            match row {
                Row::Text(number, text) => {
                    let n = paint(&format!("{number:>width$}"), Style::Gutter, color);
                    out.push_str(trim_end(&format!("{n} {bar} {text}")));
                }
                Row::Marks(text) => out.push_str(trim_end(&format!("{pad} {bar} {text}"))),
                Row::Elided => out.push_str(&paint("...", Style::Gutter, color)),
            }
            out.push('\n');
        }
        if !quote.rows.is_empty() && has_tail {
            out.push_str(&format!("{pad} {bar}\n"));
        }
        let indent = width.saturating_add(1);
        for note in &self.notes {
            push_wrapped(&mut out, indent, "note", note, color);
        }
        if let Some(help) = &self.help {
            push_wrapped(&mut out, indent, "help", help, color);
        }
        out
    }
}

fn trim_end(line: &str) -> &str {
    line.trim_end_matches(' ')
}

/// Digits of the largest line number shown, at least 2.
fn gutter_width(max_line: u32) -> usize {
    max_line.to_string().len().max(2)
}

/// Lines of a quote under `-->`.
enum Row {
    /// A source line: its number and its displayed text.
    Text(u32, String),
    /// Carets (and the label) under the line above.
    Marks(String),
    /// `...` in place of the lines between the first and the last.
    Elided,
}

struct Quote {
    rows: Vec<Row>,
    max_line: u32,
}

/// Widest quote, in columns (the formatter's line limit, spec 3.10).
const QUOTE_WIDTH: usize = 100;
/// Columns kept before the span when a long line is cut.
const QUOTE_CONTEXT: usize = 40;

/// The quote of a location: the lines of its span with carets.
fn quote(loc: &Location, source: &Source, label: Option<&str>, style: Style, color: bool) -> Quote {
    let empty = Quote {
        rows: Vec::new(),
        max_line: loc.line,
    };
    if source.is_blank() || source.line(loc.line).is_none() {
        return empty;
    }
    let first = loc.line;
    let last = loc.end_line.max(first);
    let mut lines: Vec<u32> = (first..=last).collect();
    let elide = lines.len() > 3;
    if elide {
        lines = vec![first, last];
    }
    let mut rows = Vec::new();
    for (i, &number) in lines.iter().enumerate() {
        let units = source.line(number).unwrap_or_default();
        let content_end = units
            .iter()
            .rposition(|u| !matches!(u, Unit::Char(c) if c.is_whitespace()))
            .map_or(0, |p| p + 1);
        let first_code = units
            .iter()
            .position(|u| !matches!(u, Unit::Char(c) if c.is_whitespace()))
            .unwrap_or(0);
        let from = if number == first {
            column_index(loc.column)
        } else {
            first_code
        };
        let to = if number == last {
            column_index(loc.end_column)
        } else {
            content_end
        };
        let is_last = number == last;
        let (text, marks) = mark_line(units, from, to);
        rows.push(Row::Text(number, text));
        let carets = paint(&marks.carets, style, color);
        let mark_line = match (is_last, label) {
            (true, Some(l)) if !l.is_empty() => {
                format!(
                    "{}{carets} {}",
                    " ".repeat(marks.offset),
                    escape_controls(l)
                )
            }
            _ => format!("{}{carets}", " ".repeat(marks.offset)),
        };
        rows.push(Row::Marks(mark_line));
        if elide && i == 0 {
            rows.push(Row::Elided);
        }
    }
    Quote {
        rows,
        max_line: last,
    }
}

fn column_index(column: u32) -> usize {
    usize::try_from(column).unwrap_or(1).saturating_sub(1)
}

struct Marks {
    offset: usize,
    carets: String,
}

/// The displayed text of a line and where the carets for the units
/// `from..to` stand under it, with long lines cut to [`QUOTE_WIDTH`].
fn mark_line(units: &[Unit], from: usize, to: usize) -> (String, Marks) {
    let cells: Vec<(String, usize)> = units.iter().map(|u| u.display()).collect();
    let start_of = |i: usize| -> usize { cells.iter().take(i).map(|c| c.1).sum() };
    let total: usize = cells.iter().map(|c| c.1).sum();
    let caret_start = start_of(from);
    let caret_end = start_of(to.max(from));
    let carets = "^".repeat(caret_end.saturating_sub(caret_start).max(1));
    if total <= QUOTE_WIDTH {
        let text: String = cells.iter().map(|c| c.0.as_str()).collect();
        return (
            text,
            Marks {
                offset: caret_start,
                carets,
            },
        );
    }
    // Cut the start 40 columns before the span, then the end.
    let wanted = caret_start.saturating_sub(QUOTE_CONTEXT);
    let mut skip = 0;
    let mut cut = 0;
    while skip < cells.len() && cut < wanted {
        cut += cells[skip].1;
        skip += 1;
    }
    let prefix = if skip > 0 { "..." } else { "" };
    let rest: usize = cells.iter().skip(skip).map(|c| c.1).sum();
    let room = QUOTE_WIDTH - prefix.len();
    let (limit, suffix) = if rest > room {
        (room - 3, "...")
    } else {
        (room, "")
    };
    let mut text = prefix.to_owned();
    let mut used = 0;
    for (shown, width) in cells.iter().skip(skip) {
        if used + width > limit {
            break;
        }
        text.push_str(shown);
        used += width;
    }
    text.push_str(suffix);
    // Carets end with the visible text.
    let offset = caret_start.saturating_sub(cut) + prefix.len();
    let visible = prefix.len() + used + suffix.len();
    let count = carets.len().min(visible.saturating_sub(offset)).max(1);
    (
        text,
        Marks {
            offset,
            carets: "^".repeat(count),
        },
    )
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

/// Widest line of a note, a help line or the footer.
const TEXT_WIDTH: usize = 80;

/// `{indent}= note: text` wrapped at 80 columns, continuation lines under
/// the start of the text; text in backticks is never broken.
fn push_wrapped(out: &mut String, indent: usize, kind: &str, text: &str, color: bool) {
    let head = format!("{}= ", " ".repeat(indent));
    let prefix_width = head.len() + kind.len() + 2;
    out.push_str(&head);
    out.push_str(&paint(kind, Style::Note, color));
    out.push_str(": ");
    out.push_str(&wrap(&escape_controls(text), prefix_width));
    out.push('\n');
}

/// Breaks `text` on spaces so that each line, after `indent` columns, fits
/// in 80 columns; continuation lines start with `indent` spaces.
pub fn wrap(text: &str, indent: usize) -> String {
    let width = TEXT_WIDTH.saturating_sub(indent).max(20);
    let mut words: Vec<String> = Vec::new();
    let mut open = false;
    for word in text.split(' ') {
        let ticks = word.matches('`').count();
        match words.last_mut() {
            Some(last) if open => {
                last.push(' ');
                last.push_str(word);
            }
            _ => words.push(word.to_owned()),
        }
        if ticks % 2 == 1 {
            open = !open;
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in words {
        let fits = line.is_empty() || line.chars().count() + 1 + word.chars().count() <= width;
        if fits {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        } else {
            lines.push(std::mem::take(&mut line));
            line = word;
        }
    }
    lines.push(line);
    lines.join(&format!("\n{}", " ".repeat(indent)))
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
    render_listing(
        &Listing {
            diagnostics,
            source: None,
            file,
            limit: None,
            stopped_after: None,
        },
        color,
    )
}

/// What [`render_listing`] prints.
#[derive(Debug, Clone, Copy)]
pub struct Listing<'a> {
    /// Every diagnostic, in output order.
    pub diagnostics: &'a [Diagnostic],
    /// The text of the file the locations point into.
    pub source: Option<&'a Source>,
    /// The file named in the summary.
    pub file: Option<&'a str>,
    /// Show at most this many diagnostics (20 in `check` without
    /// `--verbose`); the footer says how many are hidden.
    pub limit: Option<usize>,
    /// Collecting stopped after this many errors.
    pub stopped_after: Option<usize>,
}

/// Diagnostics with quotes, the footer notes and the summary (US-104
/// brief, section 5).
pub fn render_listing(listing: &Listing<'_>, color: bool) -> String {
    let all = listing.diagnostics;
    let shown = listing.limit.map_or(all.len(), |l| l.min(all.len()));
    let parts: Vec<String> = all
        .iter()
        .take(shown)
        .map(|d| d.render_with(listing.source, color))
        .collect();
    let mut out = parts.join("\n");
    let mut footer: Vec<String> = Vec::new();
    if shown < all.len() {
        let hidden = &all[shown..];
        let count = |s: Severity| hidden.iter().filter(|d| d.severity == s).count();
        let mut parts = Vec::new();
        for (n, word) in [
            (count(Severity::Error), "error"),
            (count(Severity::Warning), "warning"),
        ] {
            if n > 0 {
                parts.push(format!("{n} more {}", plural_word(n, word)));
            }
        }
        if parts.is_empty() {
            parts.push(format!("{} more", hidden.len()));
        }
        footer.push(format!(
            "{} not shown; rerun with `--verbose` to see them",
            parts.join(" and ")
        ));
    }
    if let Some(n) = listing.stopped_after {
        footer.push(format!("stopped after {n} errors"));
    }
    if !footer.is_empty() || all.len() > 1 {
        out.push('\n');
    }
    for note in footer {
        // The footer is not colored (US-104 brief, section 6, "Kolor").
        out.push_str("note");
        out.push_str(": ");
        out.push_str(&wrap(&note, "note: ".len()));
        out.push('\n');
    }
    if all.len() > 1 {
        out.push_str(&summary(all, listing.file, color));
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
        out.push_str(&escape_controls(file));
    }
    out.push('\n');
    out
}

/// `1 error`, `2 errors`.
pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {}", plural_word(n, word))
}

fn plural_word(n: usize, word: &str) -> String {
    if n == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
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
             \"suggestion\":null,\"related\":[]}"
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

    fn located(line: u32, column: u32, end_line: u32, end_column: u32) -> Diagnostic {
        Diagnostic::error(Code::error(2008), "m")
            .with_location(Location {
                file: "f.rsm".into(),
                line,
                column,
                end_line,
                end_column,
            })
            .with_help("h")
    }

    // US-104: tabs are 4 columns, wide characters 2, carets follow the
    // screen, not the character count.
    #[test]
    fn us104_quote_follows_display_width() {
        let source = Source::from_bytes("\t中 x = 1\n".as_bytes());
        let text = located(1, 4, 1, 5).render_with(Some(&source), false);
        assert_eq!(
            text,
            "error[E2008]: m\n  --> f.rsm:1:4\n   |\n 1 |     中 x = 1\n   |        ^\n   |\n   = help: h\n"
        );
    }

    // US-104: an empty span is one caret, a span of more than three lines
    // shows the first and the last line around `...`.
    #[test]
    fn us104_quote_of_long_spans() {
        let source = Source::from_bytes(b"a(\n  b\n  c\n  d\n)\n");
        let text = located(1, 2, 5, 2).render_with(Some(&source), false);
        assert_eq!(
            text,
            "error[E2008]: m\n  --> f.rsm:1:2\n   |\n 1 | a(\n   |  ^\n...\n 5 | )\n   | ^\n   |\n   = help: h\n"
        );
        let text = located(1, 3, 1, 3).render_with(Some(&source), false);
        assert!(text.contains("\n 1 | a(\n   |   ^\n"), "{text}");
    }

    // US-104: lines of 100 and more get a 3-column gutter, every diagnostic
    // its own.
    #[test]
    fn us104_gutter_width() {
        let text: String = (1..=120).map(|i| format!("l{i}\n")).collect();
        let source = Source::from_bytes(text.as_bytes());
        let out = located(110, 1, 110, 5).render_with(Some(&source), false);
        assert!(
            out.starts_with("error[E2008]: m\n   --> f.rsm:110:1\n    |\n110 | l110\n    | ^^^^\n"),
            "{out}"
        );
        assert!(out.ends_with("    = help: h\n"));
    }

    // US-104: wrapping keeps text in backticks whole.
    #[test]
    fn us104_wrap_keeps_code_whole() {
        let indent = " ".repeat(70);
        // At least 20 columns of text remain after any indent.
        assert_eq!(
            wrap("aaaaaaaa `bbb ccc dd` eeee", 70),
            format!("aaaaaaaa\n{indent}`bbb ccc dd` eeee")
        );
        for line in wrap(&"word ".repeat(40), 10).lines() {
            assert!(line.chars().count() <= 80);
        }
    }
}
