//! Color choice (`--color`, `NO_COLOR`, `TERM`) and the ANSI palette.
//!
//! Color is decoration only: text with and without color is the same once
//! the escape codes are removed.

use std::ffi::OsStr;

/// Value of `--color <WHEN>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorChoice {
    /// Color when the stream is a terminal, `NO_COLOR` is unset or empty and
    /// `TERM` is not `dumb`.
    #[default]
    Auto,
    /// Always color, even with `NO_COLOR` (the explicit flag wins).
    Always,
    /// Never color.
    Never,
}

impl ColorChoice {
    /// The accepted values, in the order the help lists them.
    pub const VALUES: [&'static str; 3] = ["auto", "always", "never"];

    /// Parses a `--color` value.
    pub fn parse(value: &str) -> Option<ColorChoice> {
        match value {
            "auto" => Some(ColorChoice::Auto),
            "always" => Some(ColorChoice::Always),
            "never" => Some(ColorChoice::Never),
            _ => None,
        }
    }

    /// Whether to color one stream.
    ///
    /// `is_terminal` is about that stream alone: stdout and stderr are
    /// decided separately.
    pub fn enabled(self, is_terminal: bool, term: &Terminal) -> bool {
        match self {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => is_terminal && !term.no_color && !term.dumb,
        }
    }
}

/// What the environment says about color, read once at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Terminal {
    /// `NO_COLOR` is set to a non-empty value.
    pub no_color: bool,
    /// `TERM` is `dumb`.
    pub dumb: bool,
}

impl Terminal {
    /// Reads the values of `NO_COLOR` and `TERM`.
    pub fn from_vars(no_color: Option<&OsStr>, term: Option<&OsStr>) -> Terminal {
        Terminal {
            no_color: no_color.is_some_and(|v| !v.is_empty()),
            dumb: term.is_some_and(|v| v == "dumb"),
        }
    }
}

/// The only things `rulesmith` colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// `error`: red, bold.
    Error,
    /// `warning`: yellow, bold.
    Warning,
    /// `note` and `help`: cyan.
    Note,
    /// Line numbers and `|` gutters: blue.
    Gutter,
}

impl Style {
    const fn start(self) -> &'static str {
        match self {
            Style::Error => "\x1b[1;31m",
            Style::Warning => "\x1b[1;33m",
            Style::Note => "\x1b[36m",
            Style::Gutter => "\x1b[34m",
        }
    }
}

const RESET: &str = "\x1b[0m";

/// `text` wrapped in the escape codes of `style`, or `text` unchanged when
/// color is off.
pub fn paint(text: &str, style: Style, color: bool) -> String {
    if color {
        format!("{}{text}{RESET}", style.start())
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(no_color: Option<&str>, term: Option<&str>) -> Terminal {
        Terminal::from_vars(no_color.map(OsStr::new), term.map(OsStr::new))
    }

    // US-004: `auto` colors a terminal only.
    #[test]
    fn us004_auto_needs_a_terminal() {
        let t = term(None, Some("xterm-256color"));
        assert!(ColorChoice::Auto.enabled(true, &t));
        assert!(!ColorChoice::Auto.enabled(false, &t));
    }

    // US-004: NO_COLOR with a non-empty value turns `auto` off; empty does not.
    #[test]
    fn us004_no_color_turns_auto_off() {
        assert!(!ColorChoice::Auto.enabled(true, &term(Some("1"), None)));
        assert!(ColorChoice::Auto.enabled(true, &term(Some(""), None)));
    }

    // US-004: TERM=dumb turns `auto` off.
    #[test]
    fn us004_dumb_terminal_turns_auto_off() {
        assert!(!ColorChoice::Auto.enabled(true, &term(None, Some("dumb"))));
    }

    // US-004: `always` beats NO_COLOR and pipes; `never` always wins.
    #[test]
    fn us004_explicit_choice_wins() {
        let t = term(Some("1"), Some("dumb"));
        assert!(ColorChoice::Always.enabled(false, &t));
        assert!(!ColorChoice::Never.enabled(true, &Terminal::default()));
    }

    // US-004
    #[test]
    fn us004_parse_color_values() {
        assert_eq!(ColorChoice::parse("auto"), Some(ColorChoice::Auto));
        assert_eq!(ColorChoice::parse("always"), Some(ColorChoice::Always));
        assert_eq!(ColorChoice::parse("never"), Some(ColorChoice::Never));
        assert_eq!(ColorChoice::parse("sometimes"), None);
    }

    // US-004: paint is the identity without color.
    #[test]
    fn us004_paint() {
        assert_eq!(paint("error", Style::Error, false), "error");
        assert_eq!(paint("error", Style::Error, true), "\x1b[1;31merror\x1b[0m");
    }
}
