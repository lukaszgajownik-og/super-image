//! `rulesmith check [PATH]`: parse and validate a rules file (US-104,
//! brief `docs/ux/US-104.md`).
//!
//! The work is `rs_dsl::check_bytes`; this module finds and reads the file,
//! and turns the report into the text and JSON output of the brief.

use std::ffi::{OsStr, OsString};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use crate::app::{Context, Outcome};
use crate::cli::BIN;
use crate::codes;
use crate::diagnostic::{Diagnostic, escape_controls, plural};
use crate::exit::ExitStatus;
use crate::source::Source;
use crate::suggest;

/// The command name.
const NAME: &str = "check";
/// Id of the `PATH` argument.
const ID_PATH: &str = "path";
/// Id of `--ast`.
const ID_AST: &str = "ast";
/// The path that means stdin.
const STDIN: &str = "-";
/// How stdin is named in diagnostics.
const STDIN_NAME: &str = "<stdin>";
/// Text output shows at most this many diagnostics without `--verbose`.
const SHOWN: usize = 20;

/// The arguments and help of `check`.
pub fn args(cmd: Command) -> Command {
    cmd.arg(
        Arg::new(ID_PATH)
            .value_name("PATH")
            .value_parser(clap::value_parser!(OsString))
            .default_value(".")
            .help("Rules file (.rsm), a directory with one, or - for stdin"),
    )
    .arg(
        Arg::new(ID_AST)
            .long("ast")
            .action(ArgAction::SetTrue)
            .help("Print the AST as JSON when the file parses"),
    )
    .after_help(
        "Exit codes: 0 valid (warnings allowed), 2 wrong invocation, 3 errors in\n\
         the rules, 5 file cannot be read.",
    )
}

/// The rules file to check.
struct Input {
    /// The path as shown in diagnostics.
    shown: String,
    bytes: Vec<u8>,
}

/// Runs `check`.
pub fn run(context: &Context<'_>, matches: &ArgMatches) -> Outcome {
    let started = Instant::now();
    let path = matches
        .get_one::<OsString>(ID_PATH)
        .cloned()
        .unwrap_or_else(|| OsString::from("."));
    let want_ast = matches.get_flag(ID_AST);
    let input = match read_input(context, &path) {
        Ok(input) => input,
        Err(outcome) => return *outcome,
    };
    let report = rs_dsl::check_bytes(&input.bytes);
    let file = input.shown;
    let mut diagnostics: Vec<Diagnostic> = report
        .diagnostics
        .iter()
        .map(|d| Diagnostic::from_dsl(d, &file))
        .collect();
    if file != STDIN_NAME && !file.ends_with(".rsm") {
        for (d, dsl) in diagnostics.iter_mut().zip(&report.diagnostics) {
            if dsl.code == rs_dsl::Code::E1002 {
                let name = file.rsplit('/').next().unwrap_or(&file);
                d.notes.push(format!(
                    "`{name}` does not end in `.rsm`; is it a rules file?"
                ));
            }
        }
    }
    let valid = report.valid();
    let status = if valid {
        ExitStatus::Ok
    } else {
        ExitStatus::Invalid
    };
    let result = CheckResult {
        file: &file,
        dsl: report.dsl,
        game: report.game.as_deref(),
        valid,
        stages: Stages {
            parse: report.parse,
            validate: report.validate,
        },
        errors: report.errors(),
        warnings: report.warnings(),
        truncated: report.truncated,
        counts: report.counts.as_ref(),
        ast: want_ast.then_some(report.program.as_ref()),
    };
    let mut outcome = Outcome::new(Some(NAME), status).with_result(&result);
    outcome.diagnostics = diagnostics;
    outcome.source = Some(Source::from_bytes(&input.bytes));
    outcome.file = Some(file.clone());
    outcome.limit = (!context.options.verbose).then_some(SHOWN);
    outcome.stopped_after = report.truncated.then_some(rs_dsl::MAX_ERRORS);
    if want_ast {
        if let Some(program) = &report.program {
            outcome.stdout = serde_json::to_string(program).ok().map(|mut s| {
                s.push('\n');
                s
            });
            outcome.stdout_despite_quiet = true;
        }
    } else if valid {
        let mut text = ok_line(&file, &report);
        if context.options.verbose {
            if let Some(counts) = &report.counts {
                text.push_str(&counts_lines(counts));
            }
            text.push_str(&format!(
                "  checked in {} ms\n",
                started.elapsed().as_millis()
            ));
        }
        outcome.stdout = Some(text);
    }
    outcome
}

/// `ok: games/nim/nim.rsm is valid with 1 warning (game `nim`, dsl 0)`.
fn ok_line(file: &str, report: &rs_dsl::Report) -> String {
    let warnings = report.warnings();
    let with = if warnings == 0 {
        String::new()
    } else {
        format!(" with {}", plural(warnings, "warning"))
    };
    format!(
        "ok: {} is valid{with} (game `{}`, dsl {})\n",
        escape_controls(file),
        report.game.as_deref().unwrap_or("?"),
        report.dsl.unwrap_or(0)
    )
}

/// The declarations of `--verbose`, without zeros, wrapped at 80 columns.
fn counts_lines(c: &rs_dsl::Counts) -> String {
    let items: Vec<String> = [
        (c.params, "param"),
        (c.enums, "enum"),
        (c.component_kinds, "component kind"),
        (c.counters, "counter"),
        (c.boards, "board"),
        (c.zones, "zone"),
        (c.steps, "step"),
        (c.actions, "action"),
        (c.triggers, "trigger"),
        (c.conditions, "end condition"),
        (c.invariants, "invariant"),
        (c.goals, "goal"),
        (c.assumptions, "assumption"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, word)| plural(n, word))
    .collect();
    if items.is_empty() {
        return String::new();
    }
    let last = items.len() - 1;
    let mut out = String::new();
    let mut line = String::from(" ");
    for (i, item) in items.iter().enumerate() {
        let item = if i < last {
            format!("{item},")
        } else {
            item.clone()
        };
        if line.len() > 1 && line.chars().count() + 1 + item.chars().count() > 80 {
            out.push_str(&line);
            out.push('\n');
            line = String::from(" ");
        }
        line.push(' ');
        line.push_str(&item);
    }
    out.push_str(&line);
    out.push('\n');
    out
}

/// `result` of the `--json` envelope (US-104 brief, section 8).
#[derive(Serialize)]
struct CheckResult<'a> {
    file: &'a str,
    dsl: Option<u64>,
    game: Option<&'a str>,
    valid: bool,
    stages: Stages,
    errors: usize,
    warnings: usize,
    truncated: bool,
    counts: Option<&'a rs_dsl::Counts>,
    /// Only with `--ast`: the AST, or `null` when the file did not parse.
    #[serde(skip_serializing_if = "Option::is_none")]
    ast: Option<Option<&'a rs_dsl::Program>>,
}

#[derive(Serialize)]
struct Stages {
    parse: rs_dsl::Stage,
    validate: rs_dsl::Stage,
}

/// Finds and reads the rules file: `-` is stdin, a directory is read
/// through the one `.rsm` file directly inside it.
fn read_input(context: &Context<'_>, path: &OsStr) -> Result<Input, Box<Outcome>> {
    if path == STDIN {
        return match context.read_stdin() {
            Ok(bytes) => Ok(Input {
                shown: STDIN_NAME.to_owned(),
                bytes,
            }),
            Err(e) => Err(io_error(cannot_read(STDIN_NAME, &e, None))),
        };
    }
    let shown = display(path);
    let fs_path = Path::new(path);
    if fs_path.is_dir() {
        let mut files = rules_files(fs_path);
        let file = match files.len() {
            0 => return Err(io_error(no_rules_file(fs_path, &shown))),
            1 => files.remove(0),
            _ => return Err(several_files(&shown, &files)),
        };
        let name = display(file.file_name().unwrap_or_default());
        let shown = join(&shown, &name);
        return match std::fs::read(&file) {
            Ok(bytes) => Ok(Input { shown, bytes }),
            Err(e) => Err(io_error(cannot_read(&shown, &e, None))),
        };
    }
    match std::fs::read(fs_path) {
        Ok(bytes) => Ok(Input { shown, bytes }),
        Err(e) => Err(io_error(cannot_read(&shown, &e, Some(fs_path)))),
    }
}

fn io_error(diagnostic: Diagnostic) -> Box<Outcome> {
    Box::new(Outcome::error(Some(NAME), ExitStatus::Io, diagnostic))
}

/// The `.rsm` files directly inside `dir`, by name.
fn rules_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rsm") && p.is_file())
        .collect();
    files.sort();
    files
}

/// A path as the user typed it, with bytes that are not UTF-8 as `\xNN`.
fn display(path: &OsStr) -> String {
    if let Some(text) = path.to_str() {
        return text.to_owned();
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut out = String::new();
        for chunk in path.as_bytes().utf8_chunks() {
            out.push_str(chunk.valid());
            for b in chunk.invalid() {
                out.push_str(&format!("\\x{b:02X}"));
            }
        }
        out
    }
    #[cfg(not(unix))]
    {
        path.to_string_lossy().into_owned()
    }
}

/// `games/nim` and `nim.rsm` give `games/nim/nim.rsm`; `.` gives `nim.rsm`.
fn join(dir: &str, name: &str) -> String {
    if dir == "." {
        return name.to_owned();
    }
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        return format!("/{name}");
    }
    format!("{dir}/{name}")
}

/// `E5002`.
fn cannot_read(shown: &str, error: &std::io::Error, path: Option<&Path>) -> Diagnostic {
    let d = Diagnostic::error(codes::CANNOT_READ, format!("cannot read `{shown}`"));
    match error.kind() {
        ErrorKind::NotFound => {
            let d = d.with_note("the file does not exist");
            match path.and_then(|p| similar_file(p, shown)) {
                Some(similar) => d.with_help(format!("did you mean `{similar}`?")),
                None => {
                    d.with_help("check the path, or pass the directory that holds the `.rsm` file")
                }
            }
        }
        ErrorKind::PermissionDenied => d
            .with_note("permission denied")
            .with_help("check the permissions of the file"),
        _ => d
            .with_note(os_text(error))
            .with_help("check that the path names a readable file"),
    }
}

/// The text of a system error without `(os error N)`.
fn os_text(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

/// A file in the same directory whose name is close to the missing one.
fn similar_file(path: &Path, shown: &str) -> Option<String> {
    let typed = path.file_name()?.to_str()?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let names: Vec<String> = std::fs::read_dir(&parent)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    let mut sorted = names;
    sorted.sort();
    let refs: Vec<&str> = sorted.iter().map(String::as_str).collect();
    let best = suggest::closest(typed, &refs)?;
    let prefix = shown.rsplit_once('/').map(|(dir, _)| dir);
    Some(match prefix {
        Some(dir) => format!("{dir}/{best}"),
        None => best.to_owned(),
    })
}

/// `E5003`.
fn no_rules_file(dir: &Path, shown: &str) -> Diagnostic {
    let message = if shown == "." {
        "no rules file in the current directory".to_owned()
    } else {
        format!("no rules file in `{shown}`")
    };
    let example = first_level_example(dir).map(|(sub, file)| join(&join(shown, &sub), &file));
    let help = match example {
        Some(path) => format!("pass a file, for example `{BIN} check {path}`"),
        None => "pass the path of a `.rsm` file".to_owned(),
    };
    Diagnostic::error(codes::NO_RULES_FILE, message)
        .with_note("a directory is checked through the one `.rsm` file directly inside it")
        .with_help(help)
}

/// The first `.rsm` file, alphabetically, in a subdirectory of `dir`.
fn first_level_example(dir: &Path) -> Option<(String, String)> {
    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();
    subdirs.iter().find_map(|sub| {
        let file = rules_files(sub).into_iter().next()?;
        Some((display(sub.file_name()?), display(file.file_name()?)))
    })
}

/// `E0009`: more than one rules file, exit code 2.
fn several_files(shown: &str, files: &[PathBuf]) -> Box<Outcome> {
    let names: Vec<String> = files
        .iter()
        .map(|f| display(f.file_name().unwrap_or_default()))
        .collect();
    let message = if shown == "." {
        format!("the current directory holds {} rules files", names.len())
    } else {
        format!("`{shown}` holds {} rules files", names.len())
    };
    let quoted: Vec<String> = names.iter().take(5).map(|n| format!("`{n}`")).collect();
    let found = if names.len() > 5 {
        format!("{} and {} more", quoted.join(", "), names.len() - 5)
    } else {
        and_list(&quoted)
    };
    let first = names.first().cloned().unwrap_or_default();
    let diagnostic = Diagnostic::error(codes::SEVERAL_RULES_FILES, message)
        .with_note(format!("found {found}"))
        .with_help(format!(
            "pass one of them, for example `{BIN} check {}`",
            join(shown, &first)
        ));
    Box::new(Outcome::error(Some(NAME), ExitStatus::Usage, diagnostic))
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-104: paths shown for a directory.
    #[test]
    fn us104_join() {
        assert_eq!(join(".", "nim.rsm"), "nim.rsm");
        assert_eq!(join("games/nim", "nim.rsm"), "games/nim/nim.rsm");
        assert_eq!(join("games/nim/", "nim.rsm"), "games/nim/nim.rsm");
    }

    // US-104: system errors without `(os error N)`.
    #[test]
    fn us104_os_text() {
        let e = std::io::Error::from_raw_os_error(21);
        assert!(!os_text(&e).contains("os error"));
        let d = cannot_read(
            "x",
            &std::io::Error::from(ErrorKind::PermissionDenied),
            None,
        );
        assert_eq!(d.notes, vec!["permission denied".to_owned()]);
        assert_eq!(d.help.as_deref(), Some("check the permissions of the file"));
    }

    // US-104: the declaration counts of `--verbose`.
    #[test]
    fn us104_counts_lines() {
        let counts = rs_dsl::Counts {
            params: 1,
            enums: 1,
            component_kinds: 1,
            zones: 3,
            steps: 1,
            actions: 1,
            conditions: 2,
            invariants: 1,
            goals: 1,
            assumptions: 1,
            ..rs_dsl::Counts::default()
        };
        assert_eq!(
            counts_lines(&counts),
            "  1 param, 1 enum, 1 component kind, 3 zones, 1 step, 1 action,\n  \
             2 end conditions, 1 invariant, 1 goal, 1 assumption\n"
        );
    }

    // US-104: more than five files are counted, not listed.
    #[test]
    fn us104_several_files_note() {
        let files: Vec<PathBuf> = ["a", "b", "c", "d", "e", "f", "g"]
            .iter()
            .map(|n| PathBuf::from(format!("{n}.rsm")))
            .collect();
        let outcome = several_files("games", &files);
        let d = outcome
            .diagnostics
            .first()
            .cloned()
            .unwrap_or_else(|| Diagnostic::internal("none"));
        assert_eq!(
            d.notes,
            vec!["found `a.rsm`, `b.rsm`, `c.rsm`, `d.rsm`, `e.rsm` and 2 more".to_owned()]
        );
        assert_eq!(outcome.status, ExitStatus::Usage);
    }
}
