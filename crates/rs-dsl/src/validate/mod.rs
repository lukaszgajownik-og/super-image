//! Static validation (section 14 of the spec, D-6, D-7).
//!
//! [`validate`] checks a parsed [`Program`] and returns every error and
//! warning it finds, unsorted: `check` sorts, merges and limits them for
//! display (US-104 brief, section 5). Checks that need param values run
//! with the default params, once for each allowed player count
//! ([`crate::consteval`]); the engine repeats them for the params of the
//! game it creates (section 10.2).
//!
//! The module covers the constructs of v0 that the parser reads. The
//! constructs of US-207 (procedures, tables, patterns, `faces`, step guards)
//! are added by US-208: they get their own symbols and checks next to the
//! ones here.
//!
//! Split by concern:
//! - `symbols`: the namespace of section 6.1 and the types of section 6.3;
//! - `exprs`: names, types and zones in expressions and statements;
//! - `structure`: sections, turn, end, zones, reachability, hygiene;
//! - `instance`: constant expressions and the limits checked when a game is
//!   created (`E2013`, `E2014`, `E2028`, `E2032` - `E2034`, `W2103`);
//! - `assume`: `@assume` (`E2030`, `W2101`).

mod assume;
mod exprs;
mod instance;
mod structure;
mod symbols;

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::Program;
use crate::diagnostic::{Code, Diagnostic};
use crate::locate::Locator;
use crate::span::Span;

use symbols::{Decl, Ty};

/// Validates a parsed program. `source` is the text it was parsed from
/// (after [`crate::parse`] normalised it or not: BOM and CRLF are handled
/// here too); with it, diagnostics mark exactly the names they are about,
/// without it they mark the node that holds the name.
pub fn validate(program: &Program, source: Option<&str>) -> Vec<Diagnostic> {
    let text = source.map(normalize);
    let mut v = Validator::new(program, text.as_deref());
    v.run();
    v.finish()
}

fn normalize(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.replace("\r\n", "\n")
}

/// The state of one validation run.
pub(crate) struct Validator<'p> {
    p: &'p Program,
    loc: Locator,
    lines: Vec<String>,
    syms: BTreeMap<String, Decl>,
    /// Card kind to its fields and their types.
    fields: BTreeMap<String, Vec<(String, Ty)>>,
    /// Zone to the component kinds that can be in it (section 14.2).
    kinds: BTreeMap<String, BTreeSet<String>>,
    /// Zones that have a source (`E2017`).
    sources: BTreeSet<String>,
    /// Global names referenced somewhere (`W2102`).
    used: BTreeSet<String>,
    /// A name could not be resolved (`E2002` - `E2005`): whole-file
    /// analyses would report consequences of it (US-104 brief, "Bez
    /// kaskad").
    unresolved: bool,
    out: Vec<Diagnostic>,
}

impl<'p> Validator<'p> {
    fn new(p: &'p Program, text: Option<&str>) -> Validator<'p> {
        Validator {
            p,
            loc: text.map(Locator::new).unwrap_or_default(),
            lines: text
                .map(|t| t.split('\n').map(str::to_owned).collect())
                .unwrap_or_default(),
            syms: BTreeMap::new(),
            fields: BTreeMap::new(),
            kinds: BTreeMap::new(),
            sources: BTreeSet::new(),
            used: BTreeSet::new(),
            unresolved: false,
            out: Vec::new(),
        }
    }

    fn run(&mut self) {
        self.collect_symbols();
        self.collect_kinds();
        self.check_structure();
        self.check_declarations();
        self.check_rules();
        self.check_instances();
        self.check_assumptions();
        self.check_whole_file();
    }

    fn finish(self) -> Vec<Diagnostic> {
        self.out
    }

    /// Records a diagnostic. Unknown names switch on the cascade guard.
    fn push(&mut self, d: Diagnostic) {
        if matches!(
            d.code,
            Code::E2002 | Code::E2003 | Code::E2004 | Code::E2005
        ) {
            self.unresolved = true;
        }
        self.out.push(d);
    }

    /// The source text of a one-line span, if the source is known.
    fn text_of(&self, span: Span) -> Option<String> {
        if span.is_unknown() || span.line != span.end_line {
            return None;
        }
        let line = self
            .lines
            .get(usize::try_from(span.line).ok()?.checked_sub(1)?)?;
        let from = usize::try_from(span.column).ok()?.checked_sub(1)?;
        let to = usize::try_from(span.end_column).ok()?.checked_sub(1)?;
        Some(
            line.chars()
                .skip(from)
                .take(to.saturating_sub(from))
                .collect(),
        )
    }

    /// The line where a declaration is, for "(declared at line N)".
    fn decl_line(&self, name: &str) -> Option<u32> {
        self.syms.get(name).map(|d| d.line).filter(|l| *l > 0)
    }

    /// The span of `name` at the start of `span` (a zone ref, a call, a
    /// field): the first `len(name)` characters.
    fn head(span: Span, name: &str) -> Span {
        if span.is_unknown() {
            return span;
        }
        let len = u32::try_from(name.chars().count()).unwrap_or(0);
        Span::new(
            span.line,
            span.column,
            span.line,
            span.column.saturating_add(len),
        )
    }
}

/// `80000` as `80_000`, as numbers are written in the DSL.
pub(crate) fn grouped(n: i128) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    let len = digits.len();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && len.saturating_sub(i).checked_rem(3) == Some(0) {
            out.push('_');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `a`, `a and b`, `a, b and c`.
pub(crate) fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-104: numbers in messages are grouped like DSL literals.
    #[test]
    fn us104_grouped_numbers() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(65_536), "65_536");
        assert_eq!(grouped(1_048_576), "1_048_576");
        assert_eq!(grouped(-2_000), "-2_000");
        assert_eq!(
            and_list(&["a".into(), "b".into(), "c".into()]),
            "a, b and c"
        );
    }
}
