//! US-004 acceptance tests (black box): the empty `rulesmith` CLI.
//!
//! Every test runs the real `rulesmith` binary and looks only at its exit
//! code, stdout and stderr. The expected behaviour comes from the story
//! (`docs/user-stories.md`, US-004), the CLI contract in `docs/ux/US-004.md`
//! and the orchestrator's decisions at the end of that brief (no story
//! numbers in the output).
//!
//! The randomized test at the end is a small, seeded property test written
//! by hand: the workspace pins every external crate and adds them only in a
//! commit of their own, so a test branch does not pull in `proptest`.
//!
//! US-004 CLI N-8 D-7 G-4

use std::ffi::{OsStr, OsString};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_rulesmith");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The ten commands in the order of the PRD work loop, with the summary
/// and the milestone from the brief's table.
const COMMANDS: [(&str, &str, &str); 10] = [
    ("init", "Create a game project: rules, config, runs", "M4"),
    (
        "translate",
        "Turn a plain-language description into DSL",
        "M5",
    ),
    (
        "check",
        "Parse and validate rules, run control scenarios",
        "M1",
    ),
    ("explain", "Describe the DSL rules in plain English", "M5"),
    (
        "fuzz",
        "Hunt for deadlocks, endless games, dead elements",
        "M3a",
    ),
    ("sim", "Play games with bots and compute metrics", "M4"),
    (
        "goals",
        "Check design goals; non-zero exit if one fails",
        "M4",
    ),
    ("report", "Build HTML and JSON reports from runs", "M4"),
    ("replay", "Replay a recorded game step by step", "M1"),
    ("run", "Run check, fuzz, sim, goals and report", "M4"),
];

/// `rulesmith --help`, verbatim from the brief.
const HELP: &str = "\
Design and test board game rules with bots.

Usage: rulesmith [OPTIONS] <COMMAND>

Commands:
  init       Create a game project: rules, config, runs (planned)
  translate  Turn a plain-language description into DSL (planned)
  check      Parse and validate rules, run control scenarios
  explain    Describe the DSL rules in plain English (planned)
  fuzz       Hunt for deadlocks, endless games, dead elements (planned)
  sim        Play games with bots and compute metrics (planned)
  goals      Check design goals; non-zero exit if one fails (planned)
  report     Build HTML and JSON reports from runs (planned)
  replay     Replay a recorded game step by step (planned)
  run        Run check, fuzz, sim, goals and report (planned)
  help       Print this message or the help of a command

Options:
      --json          Print one JSON document on stdout
  -q, --quiet         Print errors only
  -v, --verbose       Print more detail
      --color <WHEN>  Color output: auto, always, never [default: auto]
  -h, --help          Print help
  -V, --version       Print version

Run `rulesmith <COMMAND> --help` for details on a command.
";

/// The options block of a command's help, verbatim from the brief.
const COMMAND_OPTIONS: &str = "\
Options:
      --json          Print one JSON document on stdout
  -q, --quiet         Print errors only
  -v, --verbose       Print more detail
      --color <WHEN>  Color output: auto, always, never [default: auto]
  -h, --help          Print help
";

const ENVELOPE_KEYS: [&str; 8] = [
    "schema",
    "tool",
    "version",
    "command",
    "status",
    "exit_code",
    "result",
    "diagnostics",
];

/// The command implemented by US-104; the other nine are still planned.
const IMPLEMENTED: &str = "check";

/// The commands that are still stubs (exit code 69).
fn planned() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    COMMANDS.into_iter().filter(|c| c.0 != IMPLEMENTED)
}

/// `related` (US-104, orchestrator's decision on the US-104 brief) is a
/// backward compatible extension of the diagnostic object.
const DIAGNOSTIC_KEYS: [&str; 9] = [
    "severity",
    "code",
    "message",
    "location",
    "label",
    "notes",
    "help",
    "suggestion",
    "related",
];

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

/// What one run of the binary produced.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    args: Vec<OsString>,
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn label(&self) -> String {
        let args: Vec<String> = self
            .args
            .iter()
            .map(|a| format!("{:?}", a.to_string_lossy()))
            .collect();
        format!("rulesmith {}", args.join(" "))
    }

    fn all_output(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

/// A command with a clean, predictable environment: no colour variables, a
/// colour-capable `TERM`, no backtraces and no test hooks from the outside.
fn base_command() -> Command {
    let mut cmd = Command::new(BIN);
    for var in [
        "NO_COLOR",
        "CLICOLOR",
        "CLICOLOR_FORCE",
        "FORCE_COLOR",
        "RUST_BACKTRACE",
        "RUST_LIB_BACKTRACE",
        rs_cli::app::TEST_PANIC_VAR,
    ] {
        cmd.env_remove(var);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.stdin(Stdio::null());
    cmd
}

fn finish(args: Vec<OsString>, out: Output) -> Run {
    let code = out
        .status
        .code()
        .unwrap_or_else(|| panic!("killed by a signal: {args:?} ({:?})", out.status));
    let stdout = String::from_utf8(out.stdout)
        .unwrap_or_else(|e| panic!("stdout of {args:?} is not UTF-8: {e}"));
    let stderr = String::from_utf8(out.stderr)
        .unwrap_or_else(|e| panic!("stderr of {args:?} is not UTF-8: {e}"));
    Run {
        args,
        code,
        stdout,
        stderr,
    }
}

fn run_with<I, S>(args: I, env: &[(&str, &str)]) -> Run
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<OsString> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
    let mut cmd = base_command();
    cmd.args(&args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("failed to start rulesmith");
    finish(args, out)
}

fn run<I, S>(args: I) -> Run
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_with(args, &[])
}

/// The status name the brief assigns to an exit code.
fn status_name(code: i64) -> &'static str {
    match code {
        0 => "ok",
        1 => "failed",
        2 => "usage",
        3 => "invalid",
        4 => "inconclusive",
        5 => "io",
        69 => "not_implemented",
        70 => "internal",
        130 => "interrupted",
        other => panic!("exit code {other} is not in the brief's table"),
    }
}

/// Checks the `--json` contract and returns the parsed envelope: exactly one
/// line on stdout, valid JSON, every envelope and diagnostic key present,
/// `exit_code` equal to the process exit code, `status` matching it, and
/// nothing on stderr.
fn envelope(r: &Run) -> Value {
    let who = r.label();
    assert!(
        r.stderr.is_empty(),
        "{who}: --json must leave stderr empty, got:\n{}",
        r.stderr
    );
    assert!(
        r.stdout.ends_with('\n'),
        "{who}: JSON must end with a newline, got {:?}",
        r.stdout
    );
    assert_eq!(
        r.stdout.matches('\n').count(),
        1,
        "{who}: JSON must be exactly one line, got {:?}",
        r.stdout
    );
    let v: Value = serde_json::from_str(r.stdout.trim_end())
        .unwrap_or_else(|e| panic!("{who}: stdout is not JSON ({e}): {:?}", r.stdout));
    let obj = v
        .as_object()
        .unwrap_or_else(|| panic!("{who}: envelope is not an object"));
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = ENVELOPE_KEYS.to_vec();
    want.sort_unstable();
    assert_eq!(keys, want, "{who}: envelope keys");

    assert_eq!(v["schema"], 1, "{who}: schema");
    assert_eq!(v["tool"], "rulesmith", "{who}: tool");
    assert_eq!(v["version"], VERSION, "{who}: version");
    assert!(
        v["command"].is_string() || v["command"].is_null(),
        "{who}: command must be a string or null"
    );
    assert!(
        v["result"].is_object() || v["result"].is_null(),
        "{who}: result must be an object or null"
    );
    let code = v["exit_code"]
        .as_i64()
        .unwrap_or_else(|| panic!("{who}: exit_code is not a number"));
    assert_eq!(code, i64::from(r.code), "{who}: exit_code vs process");
    assert_eq!(v["status"], status_name(code), "{who}: status");

    let diags = v["diagnostics"]
        .as_array()
        .unwrap_or_else(|| panic!("{who}: diagnostics is not an array"));
    for d in diags {
        let d = d
            .as_object()
            .unwrap_or_else(|| panic!("{who}: diagnostic is not an object"));
        let mut keys: Vec<&str> = d.keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut want = DIAGNOSTIC_KEYS.to_vec();
        want.sort_unstable();
        assert_eq!(keys, want, "{who}: diagnostic keys");
        assert!(
            matches!(d["severity"].as_str(), Some("error" | "warning" | "note")),
            "{who}: severity {:?}",
            d["severity"]
        );
        assert!(d["code"].is_string(), "{who}: code must be a string");
        assert!(d["message"].is_string(), "{who}: message must be a string");
        assert!(d["notes"].is_array(), "{who}: notes must be an array");
        assert!(
            d["help"].is_string() || d["help"].is_null(),
            "{who}: help must be a string or null"
        );
    }
    if code != 0 {
        assert!(
            !diags.is_empty(),
            "{who}: a failing run must explain itself in diagnostics"
        );
    }
    v
}

/// The three lines of `E0003` for a planned command.
fn not_implemented(command: &str, milestone: &str) -> String {
    format!(
        "error[E0003]: `rulesmith {command}` is not implemented yet\n  \
         = note: planned for milestone {milestone}\n  \
         = help: run `rulesmith --help` to see all commands\n"
    )
}

/// The help of a planned command, as in the brief, without the story
/// number (orchestrator decision 2).
fn command_help(command: &str, summary: &str, milestone: &str) -> String {
    format!(
        "{summary}\n\nNot implemented yet: planned for milestone {milestone}.\n\n\
         Usage: rulesmith {command} [OPTIONS] [ARGS]...\n\n{COMMAND_OPTIONS}"
    )
}

fn assert_width(who: &str, text: &str) {
    for line in text.lines() {
        assert!(
            line.chars().count() <= 80,
            "{who}: line longer than 80 columns ({}): {line:?}",
            line.chars().count()
        );
    }
}

fn assert_no_story_numbers(r: &Run) {
    for (name, text) in [("stdout", &r.stdout), ("stderr", &r.stderr)] {
        assert!(
            !text.contains("US-"),
            "{}: {name} mentions a story number (decision 2):\n{text}",
            r.label()
        );
    }
}

/// No traces of the argument parser's own error format (criterion 7) and
/// no default panic message.
fn assert_no_library_format(r: &Run) {
    let who = r.label();
    for needle in [
        "tip:",
        "For more information",
        "panicked at",
        "RUST_BACKTRACE",
    ] {
        assert!(
            !r.all_output().contains(needle),
            "{who}: output contains {needle:?}:\n{}",
            r.all_output()
        );
    }
    for line in r.stderr.lines() {
        assert!(
            !line.starts_with("error:") && !line.starts_with("Error:"),
            "{who}: library-style error header {line:?}"
        );
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn has_ansi(s: &str) -> bool {
    s.contains('\u{1b}')
}

// ---------------------------------------------------------------------------
// Version
// ---------------------------------------------------------------------------

// US-004 CLI: `rulesmith --version` prints the tool version.
#[test]
fn us004_version_prints_exactly_name_and_version() {
    for args in [
        vec!["--version"],
        vec!["-V"],
        vec!["--color", "never", "--version"],
        vec!["--color", "always", "-V"],
        vec!["-v", "--version"],
        vec!["--version", "--color", "never"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 0, "{}", r.label());
        assert_eq!(r.stdout, format!("rulesmith {VERSION}\n"), "{}", r.label());
        assert_eq!(r.stderr, "", "{}", r.label());
    }
}

// US-004 CLI: the version comes from Cargo.toml, not from a literal.
#[test]
fn us004_version_matches_workspace_manifest() {
    let manifest = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"),
    )
    .expect("workspace Cargo.toml");
    let in_manifest = manifest
        .lines()
        .skip_while(|l| l.trim() != "[workspace.package]")
        .find_map(|l| {
            let l = l.trim();
            l.strip_prefix("version")
                .map(|rest| rest.trim_start_matches([' ', '=']).trim_matches('"'))
        })
        .expect("version in [workspace.package]")
        .to_owned();
    let r = run(["--version"]);
    assert_eq!(r.stdout, format!("rulesmith {in_manifest}\n"));
}

// ---------------------------------------------------------------------------
// Help
// ---------------------------------------------------------------------------

// US-004 CLI: `--help` shows the ten commands, verbatim as in the brief.
#[test]
fn us004_help_matches_brief_verbatim() {
    for args in [
        vec!["--help"],
        vec!["-h"],
        vec!["help"],
        vec!["--color", "never", "--help"],
        vec!["help", "--color", "always"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 0, "{}", r.label());
        assert_eq!(r.stdout, HELP, "{}", r.label());
        assert_eq!(r.stderr, "", "{}", r.label());
    }
}

// US-004 CLI: ten commands in the PRD order, each marked `(planned)`,
// summaries of at most 50 characters without a final period.
#[test]
fn us004_help_lists_ten_planned_commands_in_order() {
    let r = run(["--help"]);
    let listed: Vec<(String, String)> = r
        .stdout
        .lines()
        .skip_while(|l| *l != "Commands:")
        .skip(1)
        .take_while(|l| !l.is_empty())
        .filter_map(|l| {
            let l = l.trim_start();
            let (name, rest) = l.split_once(' ')?;
            Some((name.to_owned(), rest.trim().to_owned()))
        })
        .filter(|(name, _)| name != "help")
        .collect();
    assert_eq!(listed.len(), 10, "listed: {listed:?}");
    for ((name, text), (want_name, summary, _)) in listed.iter().zip(COMMANDS) {
        assert_eq!(name, want_name);
        if name == IMPLEMENTED {
            assert_eq!(text, summary);
        } else {
            assert_eq!(text, &format!("{summary} (planned)"));
        }
        assert!(summary.chars().count() <= 50, "{summary}");
        assert!(!summary.ends_with('.'), "{summary}");
    }
}

// US-004 CLI: bare `rulesmith` is a usage error; help goes to stderr.
#[test]
fn us004_no_command_prints_help_on_stderr_with_code_2() {
    for args in [
        vec![],
        vec!["--"],
        vec!["--color", "never"],
        vec!["-v"],
        vec!["-q"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 2, "{}", r.label());
        assert_eq!(r.stdout, "", "{}", r.label());
        assert_eq!(r.stderr, HELP, "{}", r.label());
    }
}

// US-004 CLI: `<command> --help` and `help <command>` work (code 0) even
// though the command does not.
#[test]
fn us004_command_help_for_every_command() {
    for (name, summary, milestone) in planned() {
        let want = command_help(name, summary, milestone);
        for args in [
            vec![name, "--help"],
            vec![name, "-h"],
            vec!["help", name],
            vec!["help", "--", name],
            vec!["--color", "never", name, "--help"],
            vec![name, "--games", "10", "--help"],
        ] {
            let r = run(&args);
            assert_eq!(r.code, 0, "{}", r.label());
            assert_eq!(r.stdout, want, "{}", r.label());
            assert_eq!(r.stderr, "", "{}", r.label());
            assert_no_story_numbers(&r);
        }
    }
}

// US-004 CLI: tool-generated text fits in 80 columns.
#[test]
fn us004_generated_text_fits_80_columns() {
    let mut cases: Vec<Vec<&str>> = vec![
        vec!["--help"],
        vec![],
        vec!["help", "help"],
        vec!["--colour", "never", "check"],
        vec!["--color", "sometimes", "check"],
        vec!["-q", "-v", "check"],
        vec!["--color"],
        vec!["simulate"],
        vec!["xyzzy"],
        vec!["-x"],
    ];
    for (name, _, _) in COMMANDS {
        cases.push(vec![name]);
        cases.push(vec![name, "--help"]);
    }
    for args in cases {
        let r = run(&args);
        assert_width(&r.label(), &r.stdout);
        assert_width(&r.label(), &r.stderr);
    }
}

// ---------------------------------------------------------------------------
// Planned commands (exit 69, E0003)
// ---------------------------------------------------------------------------

// US-004 CLI N-8: an unimplemented command ends with a readable message and
// a non-zero exit code (69), whatever its arguments.
#[test]
fn us004_every_command_is_a_stub_with_code_69() {
    let extra: [&[&str]; 9] = [
        &[],
        &["games/nim"],
        &["games/nim", "--games", "100"],
        &["--games", "10", "-x"],
        &["--param", "draw=3", "--seed", "1", "--jobs", "4"],
        &["--", "--help"],
        &["help"],
        &["--version", "-V"],
        &["", ""],
    ];
    for (name, _, milestone) in planned() {
        for rest in extra {
            let mut args = vec![name];
            args.extend_from_slice(rest);
            let r = run(&args);
            assert_eq!(r.code, 69, "{}", r.label());
            assert_eq!(r.stdout, "", "{}", r.label());
            assert_eq!(r.stderr, not_implemented(name, milestone), "{}", r.label());
        }
    }
}

// US-004 CLI: `--quiet` keeps the E0003 message (it is an error) and
// `--verbose` changes nothing in M0.
#[test]
fn us004_quiet_and_verbose_keep_the_stub_error() {
    let want = not_implemented("fuzz", "M3a");
    for args in [
        vec!["fuzz", "--quiet"],
        vec!["-q", "fuzz"],
        vec!["fuzz", "-v"],
        vec!["--verbose", "fuzz"],
        vec!["-q", "-q", "fuzz"],
        vec!["-vv", "fuzz"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 69, "{}", r.label());
        assert_eq!(r.stdout, "", "{}", r.label());
        assert_eq!(r.stderr, want, "{}", r.label());
    }
}

// US-004 CLI: repeated global flags are not a usage error.
#[test]
fn us004_repeated_global_flags_are_accepted() {
    for args in [
        vec!["--json", "--json", "fuzz"],
        vec!["--json", "fuzz", "--json"],
        vec!["--color", "never", "--color", "never", "fuzz"],
        vec!["--color", "always", "fuzz", "--color", "never"],
        vec!["-q", "fuzz", "--quiet"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 69, "{}", r.label());
    }
}

// ---------------------------------------------------------------------------
// Usage errors (exit 2)
// ---------------------------------------------------------------------------

// US-004 D-7: unknown command, with and without a close name.
#[test]
fn us004_unknown_command_messages() {
    let r = run(["simulate"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, "");
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `simulate`\n  \
         = help: did you mean `sim`? Run `rulesmith --help` to see all commands\n"
    );

    let r = run(["xyzzy"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `xyzzy`\n  \
         = help: run `rulesmith --help` to see all commands\n"
    );

    // `help <unknown>` behaves like an unknown command.
    let r = run(["help", "simulate"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, "");
    assert!(
        r.stderr
            .starts_with("error[E0001]: unknown command `simulate`\n"),
        "{}",
        r.stderr
    );

    // Commands are case-sensitive; odd names still get E0001.
    for name in ["FUZZ", "", " fuzz", "-", "fuzz2"] {
        let r = run([name]);
        assert_eq!(r.code, 2, "{}", r.label());
        assert!(
            r.stderr.starts_with("error[E0001]: unknown command `"),
            "{}: {}",
            r.label(),
            r.stderr
        );
    }
}

// US-004 D-7: "did you mean" names the closest command. A suggestion that
// points at a different command than the obvious one misleads the user.
#[test]
fn us004_suggestion_is_the_closest_command() {
    for (typo, want) in [
        ("explian", "explain"),
        ("replya", "replay"),
        ("repot", "report"),
        ("explain1", "explain"),
        ("replay1", "replay"),
        ("chekc", "check"),
        ("fuz", "fuzz"),
        ("simm", "sim"),
        ("gaols", "goals"),
    ] {
        let r = run([typo]);
        assert_eq!(r.code, 2, "{}", r.label());
        assert!(
            r.stderr.contains(&format!("did you mean `{want}`?")),
            "`rulesmith {typo}` should suggest `{want}`, got:\n{}",
            r.stderr
        );
    }
}

// US-004 D-7: unknown option, invalid value, conflicting options, missing
// value; before and after the command.
#[test]
fn us004_option_errors_match_brief() {
    let unknown = "error[E0002]: unknown option `--colour`\n  \
                   = help: did you mean `--color`?\n";
    let invalid = "error[E0004]: invalid value `sometimes` for `--color`\n  \
                   = help: use one of: auto, always, never\n";
    let conflict = "error[E0005]: options `--quiet` and `--verbose` cannot be used together\n  \
                    = help: drop one of them\n";
    let cases: [(&[&str], &str); 5] = [
        (&["--colour", "never", "check"], unknown),
        (&["--color", "sometimes", "check"], invalid),
        (&["check", "--color", "sometimes"], invalid),
        (&["-q", "-v", "check"], conflict),
        (&["check", "-q", "-v"], conflict),
    ];
    for (args, want) in cases {
        let r = run(args);
        assert_eq!(r.code, 2, "{}", r.label());
        assert_eq!(r.stdout, "", "{}", r.label());
        assert_eq!(r.stderr, want, "{}", r.label());
    }

    for args in [
        vec!["--quiet", "check", "--verbose"],
        vec!["check", "--verbose", "--quiet"],
        vec!["-qv", "check"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 2, "{}", r.label());
        assert!(r.stderr.starts_with("error[E0005]: "), "{}", r.label());
    }

    for args in [vec!["--color"], vec!["check", "--color"]] {
        let r = run(&args);
        assert_eq!(r.code, 2, "{}", r.label());
        assert_eq!(r.stdout, "", "{}", r.label());
        assert!(
            r.stderr
                .starts_with("error[E0006]: missing value for `--color`\n"),
            "{}: {}",
            r.label(),
            r.stderr
        );
        assert!(r.stderr.contains("\n  = help: "), "{}", r.label());
    }

    for value in ["", "ALWAYS", "yes", "1", "--json"] {
        let arg = format!("--color={value}");
        let r = run([arg.as_str(), "fuzz"]);
        assert_eq!(r.code, 2, "{}", r.label());
        assert!(
            r.stderr.starts_with("error[E0004]: ") || r.stderr.starts_with("error[E0006]: "),
            "{}: {}",
            r.label(),
            r.stderr
        );
    }

    for value in ["auto", "always", "never"] {
        let r = run(["--color", value, "fuzz"]);
        assert_eq!(r.code, 69, "{}", r.label());
        let arg = format!("--color={value}");
        let r = run([arg.as_str(), "fuzz"]);
        assert_eq!(r.code, 69, "{}", r.label());
    }
}

// US-004 D-7: a value given to a flag that takes none is an invalid value
// (E0004), in the brief's message format.
#[test]
fn us004_value_for_json_flag_is_e0004() {
    let r = run(["--json=true", "fuzz"]);
    assert_eq!(r.code, 2, "{}", r.label());
    assert!(
        r.stderr
            .starts_with("error[E0004]: invalid value `true` for `--json`\n"),
        "got:\n{}",
        r.stderr
    );
}

// US-004 D-7 criterion 7: every usage error is `error[E0xxx]: ...` with a
// `= help` line and nothing from the parsing library.
#[test]
fn us004_usage_errors_use_own_format() {
    for args in [
        vec!["simulate"],
        vec!["--colour", "never", "check"],
        vec!["--color", "sometimes", "check"],
        vec!["-q", "-v", "check"],
        vec!["--color"],
        vec!["-x"],
        vec!["--json=true", "fuzz"],
        vec!["help", "fuzz", "sim"],
        vec!["help", "simulate"],
        vec!["--help=yes"],
        vec!["--version=1"],
    ] {
        let r = run(&args);
        let who = r.label();
        assert_eq!(r.code, 2, "{who}");
        assert_eq!(r.stdout, "", "{who}");
        let first = r.stderr.lines().next().unwrap_or_default();
        assert!(first.starts_with("error[E0"), "{who}: header {first:?}");
        let msg = first.split_once("]: ").map(|x| x.1).unwrap_or_default();
        assert!(
            msg.starts_with(|c: char| c.is_lowercase() || c == '`'),
            "{who}: message must start lower-case: {msg:?}"
        );
        assert!(!msg.ends_with('.'), "{who}: no final period: {msg:?}");
        assert!(
            r.stderr.lines().any(|l| l.starts_with("  = help: ")),
            "{who}: no `= help` line:\n{}",
            r.stderr
        );
        assert!(!r.stderr.contains("Usage:"), "{who}: library usage block");
        assert_no_library_format(&r);
    }
}

// US-004: the brief's edge-case table, row by row.
#[test]
fn us004_brief_edge_case_table() {
    let fuzz = not_implemented("fuzz", "M3a");
    let r = run::<[&str; 0], &str>([]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (2, "", HELP)
    );
    for args in [["--help"], ["-h"], ["help"]] {
        let r = run(args);
        assert_eq!((r.code, r.stdout.as_str()), (0, HELP), "{}", r.label());
    }
    let want = command_help("fuzz", COMMANDS[4].1, "M3a");
    for args in [["help", "fuzz"], ["fuzz", "--help"]] {
        let r = run(args);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want.as_str()),
            "{}",
            r.label()
        );
    }
    let r = run(["help", "simulate"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("E0001"));
    for args in [["--version"], ["-V"]] {
        let r = run(args);
        assert_eq!(
            (r.code, r.stdout.clone()),
            (0, format!("rulesmith {VERSION}\n"))
        );
    }
    let r = run(["fuzz", "--games", "10", "-x"]);
    assert_eq!((r.code, r.stderr.as_str()), (69, fuzz.as_str()));
    let a = run(["fuzz", "--json"]);
    let b = run(["--json", "fuzz"]);
    assert_eq!(a.code, 69);
    assert_eq!(a.stdout, b.stdout);
    let r = run(["fuzz", "--quiet"]);
    assert_eq!((r.code, r.stderr.as_str()), (69, fuzz.as_str()));
    let r = run_with(["--color", "always", "fuzz"], &[("NO_COLOR", "1")]);
    assert_eq!(r.code, 69);
    assert!(has_ansi(&r.stderr), "NO_COLOR=1 --color always: no colour");
    let r = run(["--color", "never", "fuzz"]);
    assert_eq!(r.code, 69);
    assert!(!has_ansi(&r.stderr));
    let r = run(["fuzz"]);
    assert_eq!((r.code, r.stdout.as_str()), (69, ""));
    let r = run(["--", "fuzz"]);
    assert_eq!((r.code, r.stderr.as_str()), (69, fuzz.as_str()));
}

// ---------------------------------------------------------------------------
// --json
// ---------------------------------------------------------------------------

// US-004 criterion 5: the brief's JSON examples, byte for byte.
#[test]
fn us004_json_examples_from_brief() {
    let version_line = format!(
        "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{VERSION}\",\"command\":\"version\",\
         \"status\":\"ok\",\"exit_code\":0,\"result\":{{\"name\":\"rulesmith\",\"version\":\"{VERSION}\"}},\
         \"diagnostics\":[]}}\n"
    );
    for args in [
        ["--version", "--json"],
        ["--json", "--version"],
        ["--json", "-V"],
    ] {
        let r = run(args);
        envelope(&r);
        assert_eq!(r.stdout, version_line, "{}", r.label());
    }

    let usage_line = format!(
        "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{VERSION}\",\"command\":null,\
         \"status\":\"usage\",\"exit_code\":2,\"result\":null,\"diagnostics\":[{{\"severity\":\"error\",\
         \"code\":\"E0001\",\"message\":\"unknown command `simulate`\",\"location\":null,\"label\":null,\
         \"notes\":[],\"help\":\"did you mean `sim`? Run `rulesmith --help` to see all commands\",\
         \"suggestion\":null,\"related\":[]}}]}}\n"
    );
    let r = run(["--json", "simulate"]);
    envelope(&r);
    assert_eq!(r.stdout, usage_line);
}

// US-004 criterion 5: the envelope of every planned command.
#[test]
fn us004_json_stub_envelope_for_every_command() {
    for (name, _, milestone) in planned() {
        let r = run(["--json", name]);
        let v = envelope(&r);
        assert_eq!(r.code, 69, "{}", r.label());
        assert_eq!(v["command"], name);
        assert_eq!(v["status"], "not_implemented");
        assert!(v["result"].is_null());
        let diags = v["diagnostics"].as_array().expect("array");
        assert_eq!(diags.len(), 1, "{}", r.label());
        let d = &diags[0];
        assert_eq!(d["severity"], "error");
        assert_eq!(d["code"], "E0003");
        assert_eq!(
            d["message"],
            format!("`rulesmith {name}` is not implemented yet")
        );
        assert!(d["location"].is_null() && d["label"].is_null() && d["suggestion"].is_null());
        assert_eq!(
            d["notes"],
            serde_json::json!([format!("planned for milestone {milestone}")])
        );
        assert_eq!(d["help"], "run `rulesmith --help` to see all commands");
        assert_no_story_numbers(&r);
    }
}

// US-004: `--json` means the same before and after the command, and among
// the stub's own arguments.
#[test]
fn us004_json_position_does_not_matter() {
    for (name, _, _) in planned() {
        let before = run(["--json", name]);
        for args in [
            vec![name, "--json"],
            vec![name, "x", "--json", "y"],
            vec!["--color", "never", name, "--games", "--json"],
            vec!["-q", "--json", name],
        ] {
            let r = run(&args);
            envelope(&r);
            assert_eq!(r.stdout, before.stdout, "{}", r.label());
            assert_eq!(r.code, before.code, "{}", r.label());
        }
    }
}

// US-004: `--json` after `--` is not a flag; `--json` before it is.
#[test]
fn us004_json_after_double_dash_is_not_a_flag() {
    let r = run(["fuzz", "--", "--json"]);
    assert_eq!(r.code, 69);
    assert_eq!(r.stdout, "", "JSON after `--` must not switch to JSON");
    assert_eq!(r.stderr, not_implemented("fuzz", "M3a"));

    let r = run(["--", "--json", "fuzz"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, "");

    let r = run(["--json", "--", "fuzz"]);
    let v = envelope(&r);
    assert_eq!(r.code, 69);
    assert_eq!(v["command"], "fuzz");
}

// US-004 criterion 5: usage errors still produce one valid envelope.
#[test]
fn us004_json_usage_errors() {
    for (args, code) in [
        (vec!["--json"], "E0"),
        (vec!["--json", "simulate"], "E0001"),
        (vec!["--json", "help", "simulate"], "E0001"),
        (vec!["--json", "--colour", "never", "check"], "E0002"),
        (vec!["--json", "--color", "sometimes", "check"], "E0004"),
        (vec!["check", "--color", "sometimes", "--json"], "E0004"),
        (vec!["--json", "-q", "-v", "check"], "E0005"),
        (vec!["--json", "--color"], "E0006"),
        (vec!["--json", "-x"], "E0002"),
        (vec!["--json", "help", "fuzz", "sim"], "E0"),
        (vec!["--json", ""], "E0001"),
        (vec!["--json", "a\"b\\c\u{1}\u{7f}"], "E0001"),
    ] {
        let r = run(&args);
        let v = envelope(&r);
        assert_eq!(r.code, 2, "{}", r.label());
        assert_eq!(v["status"], "usage");
        assert!(v["result"].is_null(), "{}", r.label());
        let first = &v["diagnostics"][0];
        assert_eq!(first["severity"], "error", "{}", r.label());
        assert!(
            first["code"].as_str().is_some_and(|c| c.starts_with(code)),
            "{}: code {:?}, want {code}",
            r.label(),
            first["code"]
        );
        assert!(first["help"].is_string(), "{}: no help", r.label());
    }
}

// US-004: `--json` is honoured when it follows a flag whose value is
// missing. `--color --json` cannot mean "colour = --json" (that value is
// rejected as missing), so the raw `--json` before `--` must switch the
// output to JSON.
#[test]
fn us004_json_after_flag_missing_its_value() {
    for args in [
        vec!["--color", "--json", "fuzz"],
        vec!["fuzz", "--color", "--json"],
    ] {
        let r = run(&args);
        assert_eq!(r.code, 2, "{}", r.label());
        let v = envelope(&r);
        assert_eq!(v["diagnostics"][0]["code"], "E0006", "{}", r.label());
    }
}

// US-004: `--help --json` lists the commands for a model.
#[test]
fn us004_json_help_lists_commands() {
    for args in [
        vec!["--help", "--json"],
        vec!["--json", "--help"],
        vec!["--json", "-h"],
        vec!["--json", "help"],
        vec!["help", "--json"],
    ] {
        let r = run(&args);
        let v = envelope(&r);
        assert_eq!(r.code, 0, "{}", r.label());
        assert_eq!(v["command"], "help");
        assert_eq!(v["status"], "ok");
        let cmds = v["result"]["commands"].as_array().expect("commands");
        assert_eq!(cmds.len(), 10, "{}", r.label());
        for (c, (name, summary, milestone)) in cmds.iter().zip(COMMANDS) {
            assert_eq!(c["name"], name);
            assert_eq!(c["summary"], summary);
            assert_eq!(c["implemented"], name == IMPLEMENTED);
            assert_eq!(c["milestone"], milestone);
        }
        assert_eq!(
            v["result"]["global_options"],
            serde_json::json!([
                "--json",
                "--quiet",
                "--verbose",
                "--color",
                "--help",
                "--version"
            ])
        );
        assert_eq!(v["diagnostics"], serde_json::json!([]));
        assert_no_story_numbers(&r);
    }

    // Help of one command in JSON is a valid envelope too.
    for args in [["--json", "help", "fuzz"], ["fuzz", "--help", "--json"]] {
        let r = run(args);
        let v = envelope(&r);
        assert_eq!(r.code, 0);
        assert_eq!(v["command"], "help");
    }
}

// US-004: `--json` is never coloured and `--quiet` does not change it.
#[test]
fn us004_json_is_never_coloured_and_ignores_quiet() {
    let plain = run(["--json", "fuzz"]);
    for args in [
        vec!["--json", "--color", "always", "fuzz"],
        vec!["fuzz", "--json", "--color=always"],
        vec!["--json", "-q", "fuzz"],
        vec!["--json", "-v", "fuzz"],
    ] {
        let r = run_with(&args, &[("NO_COLOR", "")]);
        envelope(&r);
        assert!(!has_ansi(&r.stdout), "{}", r.label());
        assert_eq!(r.stdout, plain.stdout, "{}", r.label());
    }
}

// ---------------------------------------------------------------------------
// Colour
// ---------------------------------------------------------------------------

// US-004: colour is an extra; the text without colour is identical, and
// only the severity, `note` and `help` labels are coloured.
#[test]
fn us004_colour_always_never_and_redirected() {
    let plain = run(["fuzz"]);
    assert!(!has_ansi(&plain.stderr), "redirected auto must not colour");

    for env in [&[][..], &[("NO_COLOR", "1")][..], &[("TERM", "dumb")][..]] {
        let r = run_with(["--color", "always", "fuzz"], env);
        assert_eq!(r.code, 69);
        assert!(has_ansi(&r.stderr), "--color always with {env:?}");
        assert_eq!(strip_ansi(&r.stderr), plain.stderr, "same text, {env:?}");
        assert_eq!(r.stdout, "");

        // Colour sits on the labels only, never on the message text.
        let lines: Vec<&str> = r.stderr.lines().collect();
        let msgs = [
            "`rulesmith fuzz` is not implemented yet",
            "planned for milestone M3a",
            "run `rulesmith --help` to see all commands",
        ];
        for (line, msg) in lines.iter().zip(msgs) {
            let at = line.find(msg).expect("message on its line");
            assert!(
                !line[at..].contains('\u{1b}'),
                "message text is coloured: {line:?}"
            );
            assert!(
                line[..at].contains('\u{1b}'),
                "label is not coloured: {line:?}"
            );
        }
        // `error` is red (SGR 31), `note`/`help` cyan (SGR 36).
        assert!(lines[0].contains("31"), "error not red: {:?}", lines[0]);
        assert!(lines[1].contains("36"), "note not cyan: {:?}", lines[1]);
        assert!(lines[2].contains("36"), "help not cyan: {:?}", lines[2]);
    }

    for env in [&[][..], &[("NO_COLOR", "")][..]] {
        for args in [
            vec!["--color", "never", "fuzz"],
            vec!["--color", "auto", "fuzz"],
        ] {
            let r = run_with(&args, env);
            assert!(!has_ansi(&r.stderr), "{} {env:?}", r.label());
        }
    }

    // Help is plain text even with --color always.
    let r = run(["--color", "always", "--help"]);
    assert!(!has_ansi(&r.stdout), "help must not be coloured");
    assert_eq!(r.stdout, HELP);
}

/// Runs a shell command under a pseudo-terminal with `script(1)`.
#[cfg(target_os = "linux")]
fn under_tty(shell: &str, env: &[(&str, &str)]) -> Option<String> {
    let probe = Command::new("script").arg("--version").output();
    if probe.is_err() {
        eprintln!("skipping: `script` is not available");
        return None;
    }
    let mut c = Command::new("script");
    c.args(["-qec", shell, "/dev/null"]);
    for var in [
        "NO_COLOR",
        "CLICOLOR",
        "CLICOLOR_FORCE",
        "FORCE_COLOR",
        "RUST_BACKTRACE",
        rs_cli::app::TEST_PANIC_VAR,
    ] {
        c.env_remove(var);
    }
    c.env("TERM", "xterm-256color");
    for (k, v) in env {
        c.env(k, v);
    }
    c.stdin(Stdio::null());
    let out = c.output().expect("script");
    Some(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
}

#[cfg(target_os = "linux")]
fn quoted_bin() -> String {
    format!("'{}'", BIN.replace('\'', r"'\''"))
}

// US-004: `auto` colours a terminal unless NO_COLOR is a non-empty string
// or TERM is `dumb`; each stream is judged on its own.
#[cfg(target_os = "linux")]
#[test]
fn us004_colour_auto_on_a_terminal() {
    let bin = quoted_bin();
    let fuzz = format!("{bin} fuzz");
    let Some(tty) = under_tty(&fuzz, &[]) else {
        return;
    };
    assert!(has_ansi(&tty), "auto on a terminal must colour:\n{tty:?}");
    assert_eq!(strip_ansi(&tty), not_implemented("fuzz", "M3a"));

    // no-color.org: an empty NO_COLOR does not disable colour.
    let empty = under_tty(&fuzz, &[("NO_COLOR", "")]).expect("script");
    assert!(has_ansi(&empty), "NO_COLOR=\"\" must not disable colour");

    for env in [[("NO_COLOR", "1")], [("NO_COLOR", "0")], [("TERM", "dumb")]] {
        let out = under_tty(&fuzz, &env).expect("script");
        assert!(!has_ansi(&out), "{env:?}: {out:?}");
        assert_eq!(out, not_implemented("fuzz", "M3a"));
    }

    let never = under_tty(&format!("{bin} --color never fuzz"), &[]).expect("script");
    assert!(!has_ansi(&never), "--color never on a terminal: {never:?}");

    // stderr to a file, stdout on the terminal: the file stays plain.
    let dir = std::env::temp_dir().join(format!("us004-tty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let err = dir.join("err.txt");
    let shell = format!("{bin} fuzz 2>'{}'", err.display());
    under_tty(&shell, &[]).expect("script");
    let text = std::fs::read_to_string(&err).expect("stderr file");
    assert!(!has_ansi(&text), "redirected stderr is coloured: {text:?}");
    let _ = std::fs::remove_dir_all(&dir);

    // stdout to /dev/null, stderr on the terminal: stderr is coloured.
    let out = under_tty(&format!("{bin} fuzz >/dev/null"), &[]).expect("script");
    assert!(has_ansi(&out), "stderr on a terminal must colour: {out:?}");

    // Help on a terminal is never coloured.
    let help = under_tty(&format!("{bin} --help"), &[]).expect("script");
    assert!(!has_ansi(&help), "help is coloured: {help:?}");
    assert_eq!(help, HELP);

    // JSON on a terminal is never coloured.
    let json = under_tty(&format!("{bin} --json --color always fuzz"), &[]).expect("script");
    assert!(!has_ansi(&json), "JSON is coloured: {json:?}");
}

// ---------------------------------------------------------------------------
// Internal errors (panic hook)
// ---------------------------------------------------------------------------

fn panicking<I, S>(args: I) -> Run
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_with(args, &[(rs_cli::app::TEST_PANIC_VAR, "1")])
}

// US-004 N-8 criterion 8: a panic ends with E9001 and code 70, not 101.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "RULESMITH_TEST_PANIC works in debug builds only"
)]
fn us004_panic_becomes_internal_error() {
    let r = panicking(["fuzz"]);
    let who = r.label();
    assert_eq!(r.code, 70, "{who}:\n{}", r.stderr);
    assert_eq!(r.stdout, "", "{who}");
    let lines: Vec<&str> = r.stderr.lines().collect();
    assert!(
        lines
            .first()
            .is_some_and(|l| l.starts_with("error[E9001]: internal error: ")),
        "{who}: first line {:?}",
        lines.first()
    );
    assert!(
        lines.contains(
            &format!(
                "  = note: this is a bug in rulesmith {VERSION}, not in your rules or command"
            )
            .as_str()
        ),
        "{who}: note line missing:\n{}",
        r.stderr
    );
    assert!(
        lines.contains(&"  = help: rerun with `--verbose`, then report the command and its output"),
        "{who}: help line missing:\n{}",
        r.stderr
    );
    assert_no_library_format(&r);
    assert_no_story_numbers(&r);
    // The E9001 lines follow the 80-column rule (brief fixed in US-004).
    for line in &lines {
        assert!(line.chars().count() <= 80, "{who}: too wide: {line:?}");
    }
}

// US-004 N-8: a panic under --json still prints exactly one valid envelope.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "RULESMITH_TEST_PANIC works in debug builds only"
)]
fn us004_panic_under_json_is_a_valid_envelope() {
    for args in [vec!["--json", "fuzz"], vec!["fuzz", "--json"]] {
        let r = panicking(&args);
        let v = envelope(&r);
        assert_eq!(r.code, 70, "{}", r.label());
        assert_eq!(v["status"], "internal");
        assert_eq!(v["diagnostics"][0]["code"], "E9001");
        assert!(
            v["diagnostics"][0]["message"]
                .as_str()
                .is_some_and(|m| m.starts_with("internal error: ")),
            "{}",
            r.label()
        );
    }
}

// US-004: `--verbose` adds a backtrace to an internal error.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "RULESMITH_TEST_PANIC works in debug builds only"
)]
fn us004_panic_with_verbose_adds_backtrace() {
    let quiet = panicking(["fuzz"]);
    let verbose = panicking(["--verbose", "fuzz"]);
    assert_eq!(verbose.code, 70);
    assert!(
        verbose.stderr.starts_with("error[E9001]: internal error: "),
        "{}",
        verbose.stderr
    );
    assert!(
        verbose.stderr.len() > quiet.stderr.len(),
        "--verbose added nothing:\n{}",
        verbose.stderr
    );
}

// ---------------------------------------------------------------------------
// Output streams that fail
// ---------------------------------------------------------------------------

// US-004 N-8: a reader that went away (closed pipe) is no reason to panic.
#[test]
fn us004_closed_stdout_pipe_does_not_panic() {
    for (args, want) in [
        (vec!["--help"], 0),
        (vec!["--version"], 0),
        (vec!["help", "fuzz"], 0),
        (vec!["--json", "--help"], 0),
        (vec!["--json", "fuzz"], 69),
        (vec!["fuzz"], 69),
    ] {
        let (reader, writer) = std::io::pipe().expect("pipe");
        drop(reader);
        let mut cmd = base_command();
        cmd.args(&args).stdout(writer).stderr(Stdio::piped());
        let out = cmd.output().expect("run");
        let r = finish(args.iter().map(OsString::from).collect(), out);
        assert_eq!(r.code, want, "{}:\n{}", r.label(), r.stderr);
        assert!(!r.stderr.contains("panicked"), "{}", r.label());
        assert!(!r.stderr.contains("E9001"), "{}", r.label());
    }
}

// US-004 N-8 G-4: output that cannot be written (full disk) is an `io`
// failure (code 5), not success. A CI script doing
// `rulesmith --json ... > result.json` must not get 0 with an empty file.
#[cfg(target_os = "linux")]
#[test]
fn us004_unwritable_stdout_is_an_io_error() {
    if !std::path::Path::new("/dev/full").exists() {
        eprintln!("skipping: no /dev/full");
        return;
    }
    for args in [
        vec!["--help"],
        vec!["--version"],
        vec!["--json", "--version"],
    ] {
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("/dev/full");
        let mut cmd = base_command();
        cmd.args(&args).stdout(full).stderr(Stdio::piped());
        let out = cmd.output().expect("run");
        let r = finish(args.iter().map(OsString::from).collect(), out);
        assert_eq!(
            r.code,
            5,
            "{}: writing to a full disk must exit 5 (io), got {} with stderr {:?}",
            r.label(),
            r.code,
            r.stderr
        );
        assert!(
            r.stderr.starts_with("error[E5"),
            "{}: expected an E5xxx diagnostic, got {:?}",
            r.label(),
            r.stderr
        );
    }
}

// US-004 N-8: stderr that cannot be written does not change the exit code.
#[cfg(target_os = "linux")]
#[test]
fn us004_unwritable_stderr_keeps_exit_code() {
    if !std::path::Path::new("/dev/full").exists() {
        return;
    }
    for (args, want) in [(vec!["fuzz"], 69), (vec!["simulate"], 2), (vec![], 2)] {
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("/dev/full");
        let mut cmd = base_command();
        cmd.args(&args).stdout(Stdio::piped()).stderr(full);
        let out = cmd.output().expect("run");
        assert_eq!(out.status.code(), Some(want), "{args:?}");
    }
}

// ---------------------------------------------------------------------------
// Unusual arguments
// ---------------------------------------------------------------------------

// US-004 N-8: arguments that are not UTF-8 never panic.
#[cfg(unix)]
#[test]
fn us004_non_utf8_arguments() {
    use std::os::unix::ffi::OsStringExt;
    let bad = || OsString::from_vec(vec![0x66, 0xff, 0xfe, 0x7a]);

    let r = run([bad()]);
    assert_eq!(r.code, 2, "{}", r.label());
    assert!(
        r.stderr.starts_with("error[E0001]: unknown command `"),
        "{}",
        r.stderr
    );

    let r = run([OsString::from("fuzz"), bad()]);
    assert_eq!(r.code, 69, "{}", r.label());
    assert_eq!(r.stderr, not_implemented("fuzz", "M3a"));

    let r = run([OsString::from("--json"), bad()]);
    let v = envelope(&r);
    assert_eq!(r.code, 2);
    assert_eq!(v["diagnostics"][0]["code"], "E0001");

    let r = run([OsString::from("fuzz"), OsString::from("--json"), bad()]);
    envelope(&r);
    assert_eq!(r.code, 69);

    let mut flag = b"--col".to_vec();
    flag.push(0xff);
    let r = run([OsString::from_vec(flag), OsString::from("fuzz")]);
    assert_eq!(r.code, 2, "{}", r.label());
    assert!(r.stderr.starts_with("error[E0002]: "), "{}", r.stderr);
}

// US-004 D-7: a non-UTF-8 value for `--color` is an invalid value (E0004)
// and `help <non-UTF-8>` is an unknown command (E0001), like their UTF-8
// counterparts.
#[cfg(unix)]
#[test]
fn us004_non_utf8_values_keep_their_error_codes() {
    use std::os::unix::ffi::OsStringExt;
    let bad = || OsString::from_vec(vec![0xff]);

    let r = run([OsString::from("--color"), bad(), OsString::from("fuzz")]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.starts_with("error[E0004]: invalid value `"),
        "--color <non-UTF-8>: {}",
        r.stderr
    );
    assert!(r.stderr.contains("for `--color`"), "{}", r.stderr);

    let r = run([OsString::from("help"), bad()]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.starts_with("error[E0001]: unknown command `"),
        "help <non-UTF-8>: {}",
        r.stderr
    );
}

/// Windows limits a whole command line (program, arguments, separators and
/// quotes) to 32 767 UTF-16 units (`CreateProcessW`); a longer one never
/// starts the program (OS error 206). Unix systems allow far more.
const WINDOWS_COMMAND_LINE_LIMIT: usize = 32_767;

/// Length of one long argument and number of short ones in
/// `us004_long_and_many_arguments`. On Windows both stay well below the
/// command-line limit; elsewhere they keep the original, larger sizes.
const LONG_ARG_LEN: usize = if cfg!(windows) {
    WINDOWS_LONG_ARG_LEN
} else {
    100_000
};
const MANY_ARGS: usize = if cfg!(windows) {
    WINDOWS_MANY_ARGS
} else {
    20_000
};
const WINDOWS_LONG_ARG_LEN: usize = 30_000;
const WINDOWS_MANY_ARGS: usize = 2_000;

/// Upper bound, in UTF-16 units, of the Windows command line that runs
/// `rulesmith` with `args`: every word (the program path first) counted as
/// if quoted, plus one separator. The arguments of the test below have no
/// quotes or backslashes, so nothing in them is escaped.
fn windows_command_line_len<S: AsRef<str>>(args: &[S]) -> usize {
    let word = |s: &str| s.encode_utf16().count() + 2;
    args.iter().fold(word(BIN), |n, a| n + 1 + word(a.as_ref()))
}

/// Fails the test, not the process start, when a command line of the test
/// would not fit on Windows.
fn assert_fits_windows<S: AsRef<str>>(args: &[S]) {
    if cfg!(windows) {
        let n = windows_command_line_len(args);
        assert!(
            n < WINDOWS_COMMAND_LINE_LIMIT,
            "test command line of {n} UTF-16 units exceeds the Windows limit"
        );
    }
}

// US-004 N-8: the Windows sizes of `us004_long_and_many_arguments` fit the
// Windows command-line limit. Checked on every OS, so a change of the sizes
// fails on Linux and macOS too, not only in the Windows CI job.
#[test]
fn us004_windows_argument_sizes_fit_the_command_line_limit() {
    // Room for a program path longer than the one of this build.
    const PATH_MARGIN: usize = 512;
    let long = "a".repeat(WINDOWS_LONG_ARG_LEN);
    let longest = [format!("sim{long}")];
    let mut many = vec!["fuzz".to_owned()];
    many.extend((0..WINDOWS_MANY_ARGS).map(|i| format!("--arg{i}")));
    for args in [&longest[..], &many[..]] {
        let n = windows_command_line_len(args) + PATH_MARGIN;
        assert!(n < WINDOWS_COMMAND_LINE_LIMIT, "{n} UTF-16 units");
    }
    assert_eq!(
        windows_command_line_len(&["ab"]),
        BIN.encode_utf16().count() + 2 + 1 + 4
    );
}

// US-004 N-8: very long and very many arguments.
#[test]
fn us004_long_and_many_arguments() {
    let long = "a".repeat(LONG_ARG_LEN);
    let flag = format!("--{long}");
    let near = format!("sim{long}");
    for args in [
        &[long.as_str()][..],
        &["fuzz", long.as_str()],
        &[flag.as_str(), "fuzz"],
        &["--json", long.as_str()],
        &[near.as_str()],
    ] {
        assert_fits_windows(args);
    }

    let r = run([long.as_str()]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.starts_with("error[E0001]: "));

    let r = run(["fuzz", long.as_str()]);
    assert_eq!(r.code, 69);
    assert_eq!(r.stderr, not_implemented("fuzz", "M3a"));

    let r = run([flag.as_str(), "fuzz"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.starts_with("error[E0002]: "));

    let r = run(["--json", long.as_str()]);
    envelope(&r);
    assert_eq!(r.code, 2);

    let r = run([near.as_str()]);
    assert_eq!(r.code, 2);

    let many: Vec<String> = (0..MANY_ARGS).map(|i| format!("--arg{i}")).collect();
    let mut args = vec!["fuzz".to_owned()];
    args.extend(many);
    assert_fits_windows(&args);
    let r = run(&args);
    assert_eq!(r.code, 69);
    assert_eq!(r.stderr, not_implemented("fuzz", "M3a"));
}

// ---------------------------------------------------------------------------
// Randomized invariants
// ---------------------------------------------------------------------------

/// xorshift64*: small, seeded, deterministic.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap_or(0)
    }
}

const TOKENS: [&str; 44] = [
    "init",
    "translate",
    "check",
    "explain",
    "fuzz",
    "sim",
    "goals",
    "report",
    "replay",
    "run",
    "help",
    "--json",
    "--json",
    "-q",
    "--quiet",
    "-v",
    "--verbose",
    "-qv",
    "--color",
    "--color=never",
    "--color=always",
    "--color=",
    "always",
    "never",
    "auto",
    "sometimes",
    "--",
    "-h",
    "--help",
    "-V",
    "--version",
    "-x",
    "--games",
    "10",
    "",
    "simulate",
    "--colour",
    "-",
    "zażółć",
    "games/nim/nim.rsm",
    "--json=1",
    "-Vh",
    "\u{1b}[31m",
    "US-301",
];

/// Whether the raw arguments ask for JSON: `--json` before any `--`.
fn wants_json(args: &[&str]) -> bool {
    args.iter()
        .take_while(|a| **a != "--")
        .any(|a| *a == "--json")
}

fn check_invariants(args: &[&str], r: &Run) {
    let who = r.label();
    assert!(
        matches!(r.code, 0 | 2 | 3 | 5 | 69),
        "{who}: exit code {} (only 0, 2, 3, 5 and 69 are in use)\nstdout: {}\nstderr: {}",
        r.code,
        r.stdout,
        r.stderr
    );
    assert_no_library_format(r);

    // Story numbers: only those the user typed may be echoed back.
    if !args.iter().any(|a| a.contains("US-")) {
        assert_no_story_numbers(r);
    }

    if wants_json(args) {
        envelope(r);
        return;
    }
    // Text mode, piped: colour only on request (`always`); otherwise an ESC
    // can only come from the user's own arguments.
    if !args
        .iter()
        .any(|a| a.contains('\u{1b}') || a.ends_with("always"))
    {
        assert!(!has_ansi(&r.all_output()), "{who}: colour while piped");
    }
    let stderr = strip_ansi(&r.stderr);
    match r.code {
        0 => {
            assert!(stderr.is_empty(), "{who}: stderr on success: {stderr}");
            assert!(!r.stdout.is_empty(), "{who}: success printed nothing");
        }
        69 => {
            assert_eq!(r.stdout, "", "{who}");
            assert!(
                stderr.starts_with("error[E0003]: `rulesmith "),
                "{who}: {stderr}"
            );
        }
        _ => {
            assert_eq!(r.stdout, "", "{who}");
            if stderr != HELP {
                let first = stderr.lines().next().unwrap_or_default();
                assert!(first.starts_with("error[E"), "{who}: header {first:?}");
                assert!(
                    stderr
                        .lines()
                        .any(|l| l.trim_start().starts_with("= help: ")),
                    "{who}: no help line:\n{stderr}"
                );
            }
        }
    }
}

fn panic_message(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "<non-string panic>".to_owned())
}

// US-004 N-8 D-7: random command lines from the CLI's own vocabulary keep
// every contract: known exit codes, no panic, own error format, one valid
// JSON envelope whenever `--json` comes before `--`, deterministic output.
#[test]
fn us004_random_command_lines_keep_the_contract() {
    const CASES: usize = 600;
    let mut rng = Rng(0x5eed_0004_cafe_f00d);
    let mut failures: Vec<String> = Vec::new();
    for case in 0..CASES {
        let len = rng.below(7);
        let args: Vec<&str> = (0..len).map(|_| TOKENS[rng.below(TOKENS.len())]).collect();
        let r = run(&args);
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            check_invariants(&args, &r);
            if case % 10 == 0 {
                let again = run(&args);
                assert_eq!(r, again, "{}: output is not deterministic", r.label());
            }
        }));
        if let Err(e) = checked {
            failures.push(panic_message(e.as_ref()));
        }
    }
    let shown: Vec<&String> = failures.iter().take(8).collect();
    assert!(
        failures.is_empty(),
        "{} of {CASES} random command lines broke the contract; first ones:\n{}",
        failures.len(),
        shown
            .iter()
            .map(|s| format!("- {s}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}
