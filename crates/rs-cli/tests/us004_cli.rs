//! US-004 acceptance tests: the empty CLI, run as a real process.
//!
//! The expected texts are copied from `docs/ux/US-004.md`, with the
//! orchestrator's decision 2 applied: tool output carries no story numbers,
//! so `planned for milestone M3a (US-301)` reads `planned for milestone M3a`.
//!
//! US-004 N-8 D-7 G-4

use std::process::{Command, Output};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const ROOT_HELP: &str = "\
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

const FUZZ_HELP: &str = "\
Hunt for deadlocks, endless games, dead elements

Not implemented yet: planned for milestone M3a.

Usage: rulesmith fuzz [OPTIONS] [ARGS]...

Options:
      --json          Print one JSON document on stdout
  -q, --quiet         Print errors only
  -v, --verbose       Print more detail
      --color <WHEN>  Color output: auto, always, never [default: auto]
  -h, --help          Print help
";

const FUZZ_NOT_IMPLEMENTED: &str = "\
error[E0003]: `rulesmith fuzz` is not implemented yet
  = note: planned for milestone M3a
  = help: run `rulesmith --help` to see all commands
";

/// The commands, their milestones (brief table) and their summaries.
const COMMANDS: [(&str, &str, &str); 10] = [
    ("init", "M4", "Create a game project: rules, config, runs"),
    (
        "translate",
        "M5",
        "Turn a plain-language description into DSL",
    ),
    (
        "check",
        "M1",
        "Parse and validate rules, run control scenarios",
    ),
    ("explain", "M5", "Describe the DSL rules in plain English"),
    (
        "fuzz",
        "M3a",
        "Hunt for deadlocks, endless games, dead elements",
    ),
    ("sim", "M4", "Play games with bots and compute metrics"),
    (
        "goals",
        "M4",
        "Check design goals; non-zero exit if one fails",
    ),
    ("report", "M4", "Build HTML and JSON reports from runs"),
    ("replay", "M1", "Replay a recorded game step by step"),
    ("run", "M4", "Run check, fuzz, sim, goals and report"),
];

/// The command implemented so far (US-104); the others are planned.
const IMPLEMENTED: &str = "check";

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

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn rulesmith_with(args: &[&str], env: &[(&str, &str)]) -> Run {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rulesmith"));
    cmd.args(args)
        .env_remove("NO_COLOR")
        .env_remove("TERM")
        .env_remove("RULESMITH_TEST_PANIC")
        .env_remove("RUST_BACKTRACE");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out: Output = cmd.output().expect("rulesmith starts");
    Run {
        code: out.status.code().expect("rulesmith exits with a code"),
        stdout: String::from_utf8(out.stdout).expect("stdout is UTF-8"),
        stderr: String::from_utf8(out.stderr).expect("stderr is UTF-8"),
    }
}

fn rulesmith(args: &[&str]) -> Run {
    rulesmith_with(args, &[])
}

fn json(text: &str) -> serde_json::Value {
    assert!(text.ends_with('\n'), "no final newline: {text:?}");
    assert_eq!(text.lines().count(), 1, "not one line: {text:?}");
    serde_json::from_str(text).unwrap_or_else(|e| panic!("invalid JSON ({e}): {text}"))
}

fn assert_envelope(value: &serde_json::Value) {
    let obj = value.as_object().expect("envelope is an object");
    let keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    let mut expected = ENVELOPE_KEYS.to_vec();
    expected.sort_unstable();
    let mut keys_sorted = keys.clone();
    keys_sorted.sort_unstable();
    assert_eq!(keys_sorted, expected);
    assert_eq!(value["schema"], 1);
    assert_eq!(value["tool"], "rulesmith");
    assert_eq!(value["version"], VERSION);
    for d in value["diagnostics"].as_array().expect("diagnostics array") {
        let mut keys: Vec<&str> = d
            .as_object()
            .expect("diagnostic is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        let mut expected = DIAGNOSTIC_KEYS.to_vec();
        expected.sort_unstable();
        assert_eq!(keys, expected);
    }
}

fn has_ansi(text: &str) -> bool {
    text.contains('\x1b')
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Version
// ---------------------------------------------------------------------------

// US-004: `rulesmith --version` prints the version of the tool (UX 1).
#[test]
fn us004_version_prints_name_and_version() {
    for flag in ["--version", "-V"] {
        let r = rulesmith(&[flag]);
        assert_eq!(r.code, 0, "{flag}");
        assert_eq!(r.stdout, format!("rulesmith {VERSION}\n"), "{flag}");
        assert_eq!(r.stderr, "", "{flag}");
    }
}

// US-004: version in JSON.
#[test]
fn us004_version_json() {
    let r = rulesmith(&["--version", "--json"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "");
    assert_eq!(
        r.stdout,
        format!(
            "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{VERSION}\",\
             \"command\":\"version\",\"status\":\"ok\",\"exit_code\":0,\
             \"result\":{{\"name\":\"rulesmith\",\"version\":\"{VERSION}\"}},\
             \"diagnostics\":[]}}\n"
        )
    );
}

// ---------------------------------------------------------------------------
// Help
// ---------------------------------------------------------------------------

// US-004: `rulesmith --help` lists the ten commands in order (UX 2).
#[test]
fn us004_help_lists_ten_commands() {
    for args in [&["--help"][..], &["-h"], &["help"]] {
        let r = rulesmith(args);
        assert_eq!(r.code, 0, "{args:?}");
        assert_eq!(r.stdout, ROOT_HELP, "{args:?}");
        assert_eq!(r.stderr, "", "{args:?}");
    }
}

// US-004: the command list of the help, in order, with `(planned)`.
#[test]
fn us004_help_commands_in_order_with_planned() {
    let r = rulesmith(&["--help"]);
    let lines: Vec<&str> = r
        .stdout
        .lines()
        .skip_while(|l| *l != "Commands:")
        .skip(1)
        .take(COMMANDS.len())
        .collect();
    for ((name, _, summary), line) in COMMANDS.iter().zip(&lines) {
        assert_eq!(line.split_whitespace().next(), Some(*name));
        // US-104: `check` is implemented and loses its mark.
        if *name == IMPLEMENTED {
            assert!(line.ends_with(summary), "{line}");
        } else {
            assert!(line.ends_with(&format!("{summary} (planned)")), "{line}");
        }
    }
}

// US-004: no help line is wider than 80 columns and decorations are ASCII.
#[test]
fn us004_help_fits_80_columns() {
    for args in [&["--help"][..], &["fuzz", "--help"]] {
        let r = rulesmith(args);
        for line in r.stdout.lines() {
            assert!(line.chars().count() <= 80, "too wide: {line}");
            assert!(line.is_ascii(), "not ASCII: {line}");
        }
    }
}

// US-004: no command prints the help on stderr and exits with 2.
#[test]
fn us004_no_command_is_usage_error() {
    let r = rulesmith(&[]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, "");
    assert_eq!(r.stderr, ROOT_HELP);
}

// US-004: help of a command, also through `help <command>`, exit code 0.
#[test]
fn us004_command_help() {
    for args in [&["fuzz", "--help"][..], &["help", "fuzz"], &["fuzz", "-h"]] {
        let r = rulesmith(args);
        assert_eq!(r.code, 0, "{args:?}");
        assert_eq!(r.stdout, FUZZ_HELP, "{args:?}");
        assert_eq!(r.stderr, "", "{args:?}");
    }
}

// US-004: every command has a help that names its milestone.
#[test]
fn us004_every_command_help_names_milestone() {
    for (name, milestone, summary) in COMMANDS.into_iter().filter(|c| c.0 != IMPLEMENTED) {
        let r = rulesmith(&["help", name]);
        assert_eq!(r.code, 0, "{name}");
        assert!(
            r.stdout.starts_with(&format!(
                "{summary}\n\nNot implemented yet: planned for milestone {milestone}.\n\n\
                 Usage: rulesmith {name} [OPTIONS] [ARGS]...\n"
            )),
            "{name}: {}",
            r.stdout
        );
    }
}

// US-004: `rulesmith help simulate` is the unknown-command error.
#[test]
fn us004_help_of_unknown_command() {
    let r = rulesmith(&["help", "simulate"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, "");
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `simulate`\n  \
         = help: did you mean `sim`? Run `rulesmith --help` to see all commands\n"
    );
}

// US-004: `--help --json` lists the commands for a model.
#[test]
fn us004_help_json() {
    let r = rulesmith(&["--help", "--json"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "");
    let v = json(&r.stdout);
    assert_envelope(&v);
    assert_eq!(v["command"], "help");
    assert_eq!(v["status"], "ok");
    assert_eq!(v["exit_code"], 0);
    let commands = v["result"]["commands"].as_array().expect("command list");
    assert_eq!(commands.len(), 10);
    for (c, (name, milestone, summary)) in commands.iter().zip(COMMANDS) {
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
    assert!(
        !r.stdout.contains("US-"),
        "decision 2: no story numbers in output"
    );
}

// ---------------------------------------------------------------------------
// Not implemented commands
// ---------------------------------------------------------------------------

// US-004: an unimplemented command ends with a readable message and a
// non-zero exit code, 69 (UX 3).
#[test]
fn us004_every_command_is_not_implemented() {
    for (name, milestone, _) in COMMANDS.into_iter().filter(|c| c.0 != IMPLEMENTED) {
        let expected = format!(
            "error[E0003]: `rulesmith {name}` is not implemented yet\n  \
             = note: planned for milestone {milestone}\n  \
             = help: run `rulesmith --help` to see all commands\n"
        );
        for args in [
            vec![name],
            vec![name, "games/nim", "--games", "100"],
            vec![name, "--games", "10", "-x"],
        ] {
            let r = rulesmith(&args);
            assert_eq!(r.code, 69, "{args:?}");
            assert_eq!(r.stdout, "", "{args:?}");
            assert_eq!(r.stderr, expected, "{args:?}");
        }
    }
}

// US-004: brief example, verbatim.
#[test]
fn us004_fuzz_not_implemented_example() {
    let r = rulesmith(&["fuzz", "games/nim", "--games", "100"]);
    assert_eq!(r.code, 69);
    assert_eq!(r.stderr, FUZZ_NOT_IMPLEMENTED);
    assert!(!r.stderr.contains("US-"));
}

// US-004: `--quiet` still prints the error.
#[test]
fn us004_quiet_keeps_the_error() {
    let r = rulesmith(&["fuzz", "--quiet"]);
    assert_eq!(r.code, 69);
    assert_eq!(r.stdout, "");
    assert_eq!(r.stderr, FUZZ_NOT_IMPLEMENTED);
}

// US-004: `--` ends the flags; the token after it is still the command.
#[test]
fn us004_double_dash_then_command() {
    let r = rulesmith(&["--", "fuzz"]);
    assert_eq!(r.code, 69);
    assert_eq!(r.stderr, FUZZ_NOT_IMPLEMENTED);
    // After `--`, `--json` is an argument of the command, not the flag.
    let r = rulesmith(&["--", "fuzz", "--json"]);
    assert_eq!(r.code, 69);
    assert_eq!(r.stdout, "");
    assert_eq!(r.stderr, FUZZ_NOT_IMPLEMENTED);
}

// ---------------------------------------------------------------------------
// Usage errors
// ---------------------------------------------------------------------------

// US-004: unknown command with a similar name.
#[test]
fn us004_unknown_command_with_suggestion() {
    let r = rulesmith(&["simulate"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, "");
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `simulate`\n  \
         = help: did you mean `sim`? Run `rulesmith --help` to see all commands\n"
    );
}

// US-004: unknown command without a similar name.
#[test]
fn us004_unknown_command_without_suggestion() {
    let r = rulesmith(&["xyzzy"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `xyzzy`\n  \
         = help: run `rulesmith --help` to see all commands\n"
    );
}

// US-004: unknown option, invalid value, conflicting options (brief).
#[test]
fn us004_usage_error_examples() {
    let cases: [(&[&str], &str); 3] = [
        (
            &["--colour", "never", "check"],
            "error[E0002]: unknown option `--colour`\n  \
             = help: did you mean `--color`?\n",
        ),
        (
            &["--color", "sometimes", "check"],
            "error[E0004]: invalid value `sometimes` for `--color`\n  \
             = help: use one of: auto, always, never\n",
        ),
        (
            &["-q", "-v", "check"],
            "error[E0005]: options `--quiet` and `--verbose` cannot be used together\n  \
             = help: drop one of them\n",
        ),
    ];
    for (args, expected) in cases {
        let r = rulesmith(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.stdout, "", "{args:?}");
        assert_eq!(r.stderr, expected, "{args:?}");
    }
}

// US-004: the conflict is found wherever the two flags stand.
#[test]
fn us004_quiet_verbose_conflict_anywhere() {
    for args in [
        &["--quiet", "check", "--verbose"][..],
        &["check", "x", "-q", "-v"],
        &["-qv", "check"],
    ] {
        let r = rulesmith(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.starts_with("error[E0005]: "),
            "{args:?}: {}",
            r.stderr
        );
    }
    let r = rulesmith(&["-v", "-q", "check"]);
    assert!(
        r.stderr
            .starts_with("error[E0005]: options `--verbose` and `--quiet` cannot")
    );
}

// US-004: missing value.
#[test]
fn us004_missing_value() {
    let r = rulesmith(&["--color"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0006]: missing value for `--color`\n  \
         = help: use one of: auto, always, never\n"
    );
}

// US-004: unknown option without a similar name still has a help line.
#[test]
fn us004_unknown_option_without_suggestion() {
    let r = rulesmith(&["-x", "check"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0002]: unknown option `-x`\n  \
         = help: run `rulesmith --help` to see all options\n"
    );
}

// US-004: global flags work after the command, also after its arguments.
#[test]
fn us004_global_flags_after_command() {
    let r = rulesmith(&["fuzz", "games/nim", "--color", "sometimes"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.starts_with("error[E0004]: "), "{}", r.stderr);
    let r = rulesmith(&["fuzz", "games/nim", "--games", "3", "--help"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stdout, FUZZ_HELP);
}

// US-004: clap's own error format never shows (UX 7).
#[test]
fn us004_no_clap_error_format() {
    for args in [
        &["simulate"][..],
        &["--colour", "never", "check"],
        &["--color", "sometimes", "check"],
        &["-q", "-v", "check"],
        &["--color"],
        &["-x"],
        &["help", "simulate"],
        &["help", "-x"],
        &["fuzz"],
    ] {
        let r = rulesmith(args);
        let first = r.stderr.lines().next().unwrap_or_default();
        assert!(first.starts_with("error[E"), "{args:?}: {}", r.stderr);
        assert!(r.stderr.contains("\n  = help: "), "{args:?}: {}", r.stderr);
        for clap_text in ["tip:", "For more information", "Usage:", "error: "] {
            assert!(!r.stderr.contains(clap_text), "{args:?}: {}", r.stderr);
        }
    }
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

// US-004: brief example of a usage error in JSON, verbatim.
#[test]
fn us004_json_usage_error() {
    let r = rulesmith(&["--json", "simulate"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stderr, "");
    assert_eq!(
        r.stdout,
        format!(
            "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{VERSION}\",\
             \"command\":null,\"status\":\"usage\",\"exit_code\":2,\"result\":null,\
             \"diagnostics\":[{{\"severity\":\"error\",\"code\":\"E0001\",\
             \"message\":\"unknown command `simulate`\",\"location\":null,\
             \"label\":null,\"notes\":[],\
             \"help\":\"did you mean `sim`? Run `rulesmith --help` to see all commands\",\
             \"suggestion\":null,\"related\":[]}}]}}\n"
        )
    );
}

// US-004: `--json` before and after the command gives the same envelope,
// the one of the brief (UX 5).
#[test]
fn us004_json_before_and_after_command() {
    let expected = format!(
        "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{VERSION}\",\
         \"command\":\"fuzz\",\"status\":\"not_implemented\",\"exit_code\":69,\
         \"result\":null,\"diagnostics\":[{{\"severity\":\"error\",\"code\":\"E0003\",\
         \"message\":\"`rulesmith fuzz` is not implemented yet\",\"location\":null,\
         \"label\":null,\"notes\":[\"planned for milestone M3a\"],\
         \"help\":\"run `rulesmith --help` to see all commands\",\"suggestion\":null,\"related\":[]}}]}}\n"
    );
    for args in [
        &["--json", "fuzz"][..],
        &["fuzz", "--json"],
        &["fuzz", "games/nim", "--games", "100", "--json"],
        &["fuzz", "--json", "--quiet"],
    ] {
        let r = rulesmith(args);
        assert_eq!(r.code, 69, "{args:?}");
        assert_eq!(r.stderr, "", "{args:?}");
        assert_eq!(r.stdout, expected, "{args:?}");
    }
}

// US-004: every envelope has all keys, on one line, also for errors.
#[test]
fn us004_json_envelope_always_complete() {
    for (args, code) in [
        (&["--json"][..], 2),
        (&["--json", "--colour", "x"], 2),
        (&["--json", "--color", "sometimes", "fuzz"], 2),
        (&["--json", "-q", "-v", "fuzz"], 2),
        (&["--json", "--color"], 2),
        (&["--json", "help", "fuzz"], 0),
        (&["--json", "--version"], 0),
        (&["--json", "replay"], 69),
    ] {
        let r = rulesmith(args);
        assert_eq!(r.code, code, "{args:?}");
        assert_eq!(r.stderr, "", "{args:?}");
        let v = json(&r.stdout);
        assert_envelope(&v);
        assert_eq!(v["exit_code"], code, "{args:?}");
        assert!(!has_ansi(&r.stdout));
    }
}

// US-004: JSON never has color, even when asked for.
#[test]
fn us004_json_has_no_color() {
    let r = rulesmith(&["--json", "--color", "always", "fuzz"]);
    assert!(!has_ansi(&r.stdout));
    assert_eq!(r.stderr, "");
}

// ---------------------------------------------------------------------------
// Color
// ---------------------------------------------------------------------------

// US-004: piped output has no ANSI codes by default (UX 6).
#[test]
fn us004_no_color_when_piped() {
    for args in [
        &["fuzz"][..],
        &["simulate"],
        &["--help"],
        &["--color", "auto", "fuzz"],
    ] {
        let r = rulesmith(args);
        assert!(!has_ansi(&r.stdout), "{args:?}");
        assert!(!has_ansi(&r.stderr), "{args:?}");
    }
}

// US-004: `--color always` turns color on, also with NO_COLOR; the text
// without escapes is the same as without color.
#[test]
fn us004_color_always_beats_no_color() {
    for env in [&[][..], &[("NO_COLOR", "1")], &[("TERM", "dumb")]] {
        let r = rulesmith_with(&["--color", "always", "fuzz"], env);
        assert_eq!(r.code, 69);
        assert!(
            r.stderr
                .starts_with("\x1b[1;31merror[E0003]\x1b[0m: `rulesmith fuzz`"),
            "{env:?}: {:?}",
            r.stderr
        );
        assert!(r.stderr.contains("= \x1b[36mnote\x1b[0m: "));
        assert!(r.stderr.contains("= \x1b[36mhelp\x1b[0m: "));
        assert_eq!(strip_ansi(&r.stderr), FUZZ_NOT_IMPLEMENTED);
    }
    // After the command, too.
    let r = rulesmith(&["fuzz", "x", "--color", "always"]);
    assert!(has_ansi(&r.stderr));
}

// US-004: `--color never` and NO_COLOR give plain text.
#[test]
fn us004_color_never_and_no_color() {
    let r = rulesmith_with(&["--color", "never", "fuzz"], &[("NO_COLOR", "1")]);
    assert_eq!(r.stderr, FUZZ_NOT_IMPLEMENTED);
    let r = rulesmith_with(&["fuzz"], &[("NO_COLOR", "1")]);
    assert_eq!(r.stderr, FUZZ_NOT_IMPLEMENTED);
    // Color of a usage error follows the flag even though parsing failed.
    let r = rulesmith(&["--color", "always", "simulate"]);
    assert!(has_ansi(&r.stderr));
}

// US-004: the help is never colored.
#[test]
fn us004_help_is_not_colored() {
    let r = rulesmith(&["--color", "always", "--help"]);
    assert_eq!(r.stdout, ROOT_HELP);
}

// ---------------------------------------------------------------------------
// Panics
// ---------------------------------------------------------------------------

// US-004 N-8: a panic ends with E9001 and exit code 70, not 101 (UX 8).
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "RULESMITH_TEST_PANIC works in debug builds only"
)]
fn us004_panic_is_e9001_exit_70() {
    let r = rulesmith_with(&["check", "games/nim"], &[("RULESMITH_TEST_PANIC", "1")]);
    assert_eq!(r.code, 70);
    assert_eq!(r.stdout, "");
    assert_eq!(
        r.stderr,
        format!(
            "error[E9001]: internal error: test panic requested through RULESMITH_TEST_PANIC\n  \
             = note: this is a bug in rulesmith {VERSION}, not in your rules or command\n  \
             = help: rerun with `--verbose`, then report the command and its output\n"
        )
    );
    assert!(!r.stderr.contains("panicked at"));
}

// US-004 N-8: `--verbose` adds where it panicked and a backtrace.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "RULESMITH_TEST_PANIC works in debug builds only"
)]
fn us004_panic_verbose_has_backtrace() {
    let r = rulesmith_with(&["check", "-v"], &[("RULESMITH_TEST_PANIC", "1")]);
    assert_eq!(r.code, 70);
    assert!(r.stderr.starts_with("error[E9001]: internal error: "));
    assert!(
        r.stderr.contains("\n  = note: panicked at "),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains("\n  = note: backtrace:\n"),
        "{}",
        r.stderr
    );
}

// US-004 N-8: a panic in JSON mode is still one envelope.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "RULESMITH_TEST_PANIC works in debug builds only"
)]
fn us004_panic_json() {
    let r = rulesmith_with(&["check", "--json"], &[("RULESMITH_TEST_PANIC", "1")]);
    assert_eq!(r.code, 70);
    assert_eq!(r.stderr, "");
    let v = json(&r.stdout);
    assert_envelope(&v);
    assert_eq!(v["status"], "internal");
    assert_eq!(v["exit_code"], 70);
    assert_eq!(v["command"], "check");
    assert_eq!(v["diagnostics"][0]["code"], "E9001");
}

// ---------------------------------------------------------------------------
// Fixes from the review round
// ---------------------------------------------------------------------------

// US-004: `global_options` lists what works where the help was asked for:
// `--version` only at the level of `rulesmith`.
#[test]
fn us004_command_help_json_has_no_version() {
    for args in [
        &["fuzz", "--help", "--json"][..],
        &["help", "fuzz", "--json"],
    ] {
        let r = rulesmith(args);
        assert_eq!(r.code, 0, "{args:?}");
        let v = json(&r.stdout);
        assert_envelope(&v);
        assert_eq!(
            v["result"]["global_options"],
            serde_json::json!(["--json", "--quiet", "--verbose", "--color", "--help"]),
            "{args:?}"
        );
        assert_eq!(v["result"]["commands"][0]["name"], "fuzz");
    }
}

// US-004: `--color` without a value does not swallow `--json`.
#[test]
fn us004_color_without_value_keeps_json() {
    for args in [
        &["--color", "--json", "fuzz"][..],
        &["fuzz", "--color", "--json"],
        &["--version", "--color", "--json"],
    ] {
        let r = rulesmith(args);
        assert_eq!(r.stderr, "", "{args:?}");
        let v = json(&r.stdout);
        assert_envelope(&v);
    }
    let r = rulesmith(&["--color", "--json", "fuzz"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        format!(
            "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{VERSION}\",\
             \"command\":\"fuzz\",\"status\":\"usage\",\"exit_code\":2,\"result\":null,\
             \"diagnostics\":[{{\"severity\":\"error\",\"code\":\"E0006\",\
             \"message\":\"missing value for `--color`\",\"location\":null,\
             \"label\":null,\"notes\":[],\"help\":\"use one of: auto, always, never\",\
             \"suggestion\":null,\"related\":[]}}]}}\n"
        )
    );
}

// US-004 D-7: suggestions ignore letter case and name the closest command.
#[test]
fn us004_case_insensitive_suggestion() {
    let r = rulesmith(&["FUZZ"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `FUZZ`\n  \
         = help: did you mean `fuzz`? Run `rulesmith --help` to see all commands\n"
    );
    let r = rulesmith(&["--JSON", "fuzz"]);
    assert_eq!(
        r.stderr,
        "error[E0002]: unknown option `--JSON`\n  = help: did you mean `--json`?\n"
    );
    let r = rulesmith(&["rep"]);
    assert_eq!(
        r.stderr,
        "error[E0001]: unknown command `rep`\n  \
         = help: run `rulesmith --help` to see all commands\n"
    );
}

// US-004 D-7: E0008 in the brief's own wording, never clap's.
#[test]
fn us004_unexpected_argument_wording() {
    let r = rulesmith(&["help", "fuzz", "extra"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0008]: unexpected argument `extra`\n  \
         = help: run `rulesmith help --help` to see the usage\n"
    );
    let r = rulesmith(&["--json=1", "fuzz"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stderr,
        "error[E0004]: invalid value `1` for `--json`\n  \
         = help: `--json` takes no value; drop `=1`\n"
    );
}

// US-004: user text echoed in a message cannot inject terminal sequences.
#[test]
fn us004_control_characters_are_escaped() {
    let r = rulesmith(&["\u{1b}[31mfuzz"]);
    assert_eq!(r.code, 2);
    assert!(!has_ansi(&r.stderr), "{:?}", r.stderr);
    assert!(
        r.stderr
            .starts_with("error[E0001]: unknown command `\\u{1b}[31mfuzz`\n"),
        "{:?}",
        r.stderr
    );
    let r = rulesmith(&["--x\u{7}"]);
    assert!(
        r.stderr
            .starts_with("error[E0002]: unknown option `--x\\u{7}`\n"),
        "{:?}",
        r.stderr
    );
}
