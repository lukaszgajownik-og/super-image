//! `check`: parse, then validate, and put the diagnostics in the order and
//! shape of the US-104 brief (section 5): errors first, then warnings, each
//! group by line, column and code; repeated diagnostics merged into one
//! with the other places in `related`; at most 100 errors.
//!
//! The text and JSON rendering belong to the host (`rulesmith check`). This
//! module is pure: it takes the bytes of a file and returns data.

use serde::Serialize;

use crate::ast::{Board, Component, Program, Stmt};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::span::Span;
use crate::{fixes, lexer, parser, validate};

/// Most errors collected for one file (US-104 brief, section 5).
pub const MAX_ERRORS: usize = 100;

/// How a stage of `check` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// It ran and found no error.
    Passed,
    /// It ran and found an error.
    Failed,
    /// It did not run, because an earlier stage failed.
    Skipped,
}

/// The number of declarations of each kind (`result.counts` of the
/// brief).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    /// `param`.
    pub params: usize,
    /// `enum`.
    pub enums: usize,
    /// `token` and `card`.
    pub component_kinds: usize,
    /// `counter`.
    pub counters: usize,
    /// `graph` and `grid`.
    pub boards: usize,
    /// `zone`.
    pub zones: usize,
    /// `step`.
    pub steps: usize,
    /// `action`.
    pub actions: usize,
    /// `trigger`.
    pub triggers: usize,
    /// `condition`.
    pub conditions: usize,
    /// `invariant`.
    pub invariants: usize,
    /// `goal`.
    pub goals: usize,
    /// `@assume`.
    pub assumptions: usize,
}

/// The result of checking one file.
#[derive(Clone, Debug)]
pub struct Report {
    /// The AST, when the parser accepted the file.
    pub program: Option<Program>,
    /// The version in the header as written (`1` for `dsl 1`), `None`
    /// without a header or for a version that is not an integer.
    pub dsl: Option<u64>,
    /// The game's name, when the `game` header could be read.
    pub game: Option<String>,
    /// Parser stage.
    pub parse: Stage,
    /// Validation stage.
    pub validate: Stage,
    /// Errors, then warnings, in the order of the brief, merged.
    pub diagnostics: Vec<Diagnostic>,
    /// `true` when collecting stopped at [`MAX_ERRORS`].
    pub truncated: bool,
    /// Declarations per kind, when the parser accepted the file.
    pub counts: Option<Counts>,
}

impl Report {
    /// Errors in [`Report::diagnostics`].
    pub fn errors(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity() == Severity::Error)
            .count()
    }

    /// Warnings in [`Report::diagnostics`].
    pub fn warnings(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity() == Severity::Warning)
            .count()
    }

    /// `true` when there is no error (warnings are allowed).
    pub fn valid(&self) -> bool {
        self.errors() == 0
    }
}

/// The note for a file with NUL bytes, which no text file has.
const BINARY: &str = "the file looks binary, not a rules file";

/// Checks the bytes of a `.rsm` file: UTF-8, header, syntax, validation.
pub fn check_bytes(bytes: &[u8]) -> Report {
    match core::str::from_utf8(bytes) {
        Ok(text) => {
            let mut report = check(text);
            if bytes.contains(&0)
                && let Some(first) = report.diagnostics.first_mut()
            {
                first.details_mut().notes.push(BINARY.into());
            }
            report
        }
        Err(e) => {
            let lossy = String::from_utf8_lossy(bytes);
            let text = lexer::normalize(&lossy);
            let mut d = match lexer::decode(bytes) {
                Err(d) => d,
                Ok(_) => Diagnostic::new(Code::E1003, Span::point(1, 1), "invalid UTF-8"),
            };
            let bad = bytes.get(e.valid_up_to()).copied().unwrap_or(0);
            let len = e.error_len().unwrap_or(1);
            d.span.end_column = d
                .span
                .column
                .saturating_add(u32::try_from(len).unwrap_or(1));
            d.message = "the file is not valid UTF-8".into();
            d.help = None;
            let d = d
                .label(format!("byte 0x{bad:02X} is not UTF-8"))
                .note(if bytes.contains(&0) {
                    BINARY
                } else {
                    "the file may be saved in another encoding, such as Windows-1250"
                })
                .help("save the file as UTF-8");
            failed_parse(d, &text)
        }
    }
}

/// Checks the text of a `.rsm` file.
pub fn check(source: &str) -> Report {
    let text = lexer::normalize(source);
    let parsed = lexer::check_header(&text)
        .and_then(|()| lexer::lex(&text))
        .and_then(parser::parse_tokens);
    match parsed {
        Err(d) => {
            let had_bom = source.starts_with('\u{feff}');
            failed_parse(fixes::present(d, &text, had_bom), &text)
        }
        Ok(program) => {
            let mut diagnostics = validate::validate(&program, Some(&text));
            let truncated = arrange(&mut diagnostics);
            let failed = diagnostics.iter().any(|d| d.severity() == Severity::Error);
            Report {
                dsl: header_version(&text),
                game: program.game.as_ref().map(|g| g.name.clone()),
                parse: Stage::Passed,
                validate: if failed { Stage::Failed } else { Stage::Passed },
                diagnostics,
                truncated,
                counts: Some(counts(&program)),
                program: Some(program),
            }
        }
    }
}

fn failed_parse(d: Diagnostic, text: &str) -> Report {
    Report {
        program: None,
        dsl: header_version(text),
        // After `E1001`, `E1002` or `E1003` nothing else is read (section 3.2).
        game: if d.code.stops_everything() {
            None
        } else {
            game_name(text)
        },
        parse: Stage::Failed,
        validate: Stage::Skipped,
        diagnostics: vec![d],
        truncated: false,
        counts: None,
    }
}

/// Sorts, merges and limits diagnostics (US-104 brief, section 5).
/// Returns whether errors were dropped at [`MAX_ERRORS`].
pub fn arrange(diagnostics: &mut Vec<Diagnostic>) -> bool {
    sort(diagnostics);
    let merged = merge(core::mem::take(diagnostics));
    *diagnostics = merged;
    sort(diagnostics);
    let mut errors = 0usize;
    let mut truncated = false;
    diagnostics.retain(|d| {
        if d.severity() != Severity::Error {
            return true;
        }
        errors = errors.saturating_add(1);
        if errors > MAX_ERRORS {
            truncated = true;
            return false;
        }
        true
    });
    truncated
}

fn sort(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|a, b| {
        (a.severity(), a.span.line, a.span.column, a.code).cmp(&(
            b.severity(),
            b.span.line,
            b.span.column,
            b.code,
        ))
    });
}

/// Diagnostics with the same code and message and without a fix become
/// one, at the first place, with a note on the other lines.
fn merge(sorted: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for d in sorted {
        let same = out.iter_mut().find(|o| {
            o.code == d.code
                && o.message == d.message
                && o.suggestion().is_none()
                && d.suggestion().is_none()
        });
        match same {
            Some(first) => first.details_mut().related.push(d.span),
            None => out.push(d),
        }
    }
    for d in &mut out {
        if d.related().is_empty() {
            continue;
        }
        let first_line = d.span.line;
        let mut lines: Vec<u32> = d
            .related()
            .iter()
            .map(|s| s.line)
            // The line of the diagnostic itself is in its quote already.
            .filter(|l| *l > 0 && *l != first_line)
            .collect();
        lines.dedup();
        if lines.is_empty() {
            continue;
        }
        let verb = if matches!(
            d.code,
            Code::E2002 | Code::E2003 | Code::E2004 | Code::E2005
        ) {
            "also used at"
        } else {
            "also at"
        };
        let note = format!("{verb} {}", line_list(&lines));
        d.details_mut().notes.insert(0, note);
    }
    out
}

/// `line 67`, `lines 64, 70 and 74`, at most 10 numbers then `and 4 more`.
fn line_list(lines: &[u32]) -> String {
    let shown: Vec<String> = lines.iter().take(10).map(u32::to_string).collect();
    let rest = lines.len().saturating_sub(10);
    match (shown.as_slice(), rest) {
        ([one], 0) => format!("line {one}"),
        (_, 0) => format!("lines {}", validate::and_list(&shown)),
        _ => format!("lines {} and {rest} more", shown.join(", ")),
    }
}

/// The version written in the header, if it is an integer.
fn header_version(text: &str) -> Option<u64> {
    let line = text.split('\n').find(|l| {
        let t = l.trim_start();
        !t.is_empty() && !t.starts_with("//")
    })?;
    let code = line.split("//").next().unwrap_or("").trim();
    let rest = code.strip_prefix("dsl")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let value = rest.trim_start().split([' ', '\t']).next()?;
    if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    value.replace('_', "").parse().ok()
}

/// The name after `game` at the start of a line, when the parser stopped
/// before the AST was complete.
fn game_name(text: &str) -> Option<String> {
    text.split('\n').find_map(|line| {
        let rest = line.strip_prefix("game")?;
        let rest = rest.strip_prefix([' ', '\t'])?.trim_start();
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        let valid = name.chars().next().is_some_and(|c| c.is_ascii_lowercase());
        valid.then_some(name)
    })
}

fn counts(p: &Program) -> Counts {
    let mut c = Counts {
        params: p.params.len(),
        zones: p.zones.len(),
        steps: p.turn.as_ref().map_or(0, |t| t.steps.len()),
        actions: p.actions.len(),
        triggers: p.triggers.len(),
        conditions: p.end.len(),
        invariants: p.invariants.len(),
        goals: p.goals.len(),
        boards: p.board.len(),
        ..Counts::default()
    };
    for component in &p.components {
        match component {
            Component::Enum(_) => c.enums = c.enums.saturating_add(1),
            Component::Token(_) | Component::Card(_) => {
                c.component_kinds = c.component_kinds.saturating_add(1);
            }
            Component::Counter(_) => c.counters = c.counters.saturating_add(1),
        }
    }
    c.assumptions = assumptions(p);
    c
}

/// The number of `@assume` lines in the file.
fn assumptions(p: &Program) -> usize {
    let mut n = 0usize;
    let mut add = |k: usize| n = n.saturating_add(k);
    for t in p.section_trivia.values() {
        add(t.trivia.assume.len());
    }
    let props = |m: &crate::ast::PropertyTriviaMap| -> usize {
        m.values().map(|t| t.trivia.assume.len()).sum()
    };
    if let Some(g) = &p.game {
        add(g.assume.len());
        add(props(&g.property_trivia));
    }
    if let Some(pl) = &p.players {
        add(props(&pl.property_trivia));
    }
    for x in &p.params {
        add(x.trivia.assume.len());
    }
    for x in &p.components {
        match x {
            Component::Enum(e) => add(e.trivia.assume.len()),
            Component::Token(t) => {
                add(t.trivia.assume.len());
                add(props(&t.property_trivia));
            }
            Component::Card(c) => {
                add(c.trivia.assume.len());
                add(props(&c.property_trivia));
            }
            Component::Counter(c) => add(c.trivia.assume.len()),
        }
    }
    for b in &p.board {
        match b {
            Board::Graph(g) => {
                add(g.trivia.assume.len());
                for n in &g.nodes {
                    add(n.trivia.assume.len());
                }
                for e in &g.edges {
                    add(e.trivia.assume.len());
                    for edge in &e.edges {
                        add(edge.trivia.assume.len());
                    }
                }
            }
            Board::Grid(g) => {
                add(g.trivia.assume.len());
                add(props(&g.property_trivia));
            }
        }
    }
    for z in &p.zones {
        add(z.trivia.assume.len());
        add(props(&z.property_trivia));
    }
    add(stmt_assumptions(&p.setup));
    if let Some(t) = &p.turn {
        add(props(&t.property_trivia));
        for s in &t.steps {
            add(s.trivia.assume.len());
            add(props(&s.property_trivia));
        }
    }
    for a in &p.actions {
        add(a.trivia.assume.len());
        add(props(&a.property_trivia));
        for r in &a.require {
            add(r.trivia.assume.len());
        }
        for b in a.cost.iter().chain(a.effect.iter()) {
            add(stmt_assumptions(b));
        }
    }
    for t in &p.triggers {
        add(t.trivia.assume.len());
        add(props(&t.property_trivia));
        add(stmt_assumptions(&t.effect));
    }
    for c in &p.end {
        add(c.trivia.assume.len());
        add(props(&c.property_trivia));
    }
    if let Some(s) = &p.scoring {
        add(props(&s.property_trivia));
        if let Some(f) = &s.final_block {
            add(stmt_assumptions(f));
        }
    }
    for i in &p.invariants {
        add(i.trivia.assume.len());
    }
    for g in &p.goals {
        add(g.trivia.assume.len());
    }
    n
}

fn stmt_assumptions(body: &[Stmt]) -> usize {
    body.iter()
        .map(|s| {
            let own = match s {
                Stmt::Move(x) => x.trivia.assume.len(),
                Stmt::Deal(x) => x.trivia.assume.len(),
                Stmt::Shuffle(x) => x.trivia.assume.len(),
                Stmt::Let(x) => x.trivia.assume.len(),
                Stmt::LetRoll(x) => x.trivia.assume.len(),
                Stmt::Assign(x) => x.trivia.assume.len(),
                Stmt::If(x) => x.trivia.assume.len(),
                Stmt::For(x) => x.trivia.assume.len(),
            };
            let inner = match s {
                Stmt::If(i) => i
                    .branches
                    .iter()
                    .map(|b| stmt_assumptions(&b.body))
                    .chain(i.else_branch.iter().map(|e| stmt_assumptions(&e.body)))
                    .fold(0usize, usize::saturating_add),
                Stmt::For(f) => stmt_assumptions(&f.body),
                _ => 0,
            };
            own.saturating_add(inner)
        })
        .fold(0usize, usize::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-104 D-7: repeated diagnostics are merged with a note on the lines.
    #[test]
    fn us104_merges_repeated_diagnostics() {
        let mk =
            |line| Diagnostic::new(Code::E2003, Span::new(line, 1, line, 3), "unknown zone `x`");
        let mut all: Vec<Diagnostic> = (1..=13).rev().map(mk).collect();
        all.push(Diagnostic::new(Code::W2101, Span::point(1, 1), "w"));
        let truncated = arrange(&mut all);
        assert!(!truncated);
        assert_eq!(all.len(), 2);
        let first = all.first().unwrap_or_else(|| panic!("empty"));
        assert_eq!(first.span.line, 1);
        assert_eq!(first.related().len(), 12);
        assert_eq!(
            first.notes().first().map(String::as_str),
            Some("also used at lines 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 and 2 more")
        );
        assert_eq!(line_list(&[67]), "line 67");
        assert_eq!(line_list(&[64, 70, 102]), "lines 64, 70 and 102");
    }

    // US-104: at most 100 errors are collected.
    #[test]
    fn us104_stops_after_100_errors() {
        let mut all: Vec<Diagnostic> = (1..=120)
            .map(|i| {
                Diagnostic::new(
                    Code::E2002,
                    Span::point(i, 1),
                    format!("unknown name `n{i}`"),
                )
            })
            .collect();
        assert!(arrange(&mut all));
        assert_eq!(all.len(), MAX_ERRORS);
    }

    // US-104: the header version as written.
    #[test]
    fn us104_header_version() {
        assert_eq!(header_version("dsl 0\n"), Some(0));
        assert_eq!(header_version("// x\ndsl 01\n"), Some(1));
        assert_eq!(header_version("dsl 0.1\n"), None);
        assert_eq!(header_version("dsl x\n"), None);
        assert_eq!(header_version("game g {\n"), None);
        assert_eq!(game_name("dsl 0\n\ngame nim {\n"), Some("nim".into()));
    }
}
