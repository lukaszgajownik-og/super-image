//! US-104 D-7 N-8 (tester): `rulesmith check`, black box.
//!
//! Every test runs the real binary in a scratch directory under
//! `CARGO_TARGET_TMPDIR` and looks only at the exit code, stdout and stderr.
//! Expectations come from the US-104 brief (docs/ux/US-104.md, with the
//! orchestrator's decisions at its end) and the CLI contract of US-004.
//! Paths are relative and written with `/`, which every system accepts, so
//! the tests run unchanged on Linux, macOS and Windows; arguments stay far
//! below the Windows command-line limit.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_rulesmith");
/// An example from `games/`, read at run time (the scratch workspaces of
/// the US-002 and US-005 tests copy only `crates/`).
fn example(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../games")
        .join(name)
        .join(format!("{name}.rsm"));
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn nim() -> String {
    example("nim")
}

fn war() -> String {
    example("war")
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn scratch() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "us104t-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn put(dir: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    fs::write(p, bytes).expect("write");
}

fn run_in(dir: &Path, args: &[&str], stdin: Option<&[u8]>) -> Out {
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .current_dir(dir)
        .env_remove("NO_COLOR")
        .env("TERM", "dumb")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn rulesmith");
    if let Some(input) = stdin {
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input)
            .expect("write stdin");
    }
    let o = child.wait_with_output().expect("wait");
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

fn replace_line(text: &str, n: usize, new: &str) -> String {
    text.split('\n')
        .enumerate()
        .map(|(i, l)| if i + 1 == n { new } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The one JSON document of `--json` (US-004: one line, newline, nothing
/// else; stderr empty; every key of the envelope; exit code as in it).
fn envelope(o: &Out) -> Value {
    assert!(o.stderr.is_empty(), "stderr with --json: {}", o.stderr);
    assert!(
        o.stdout.ends_with('\n') && o.stdout.matches('\n').count() == 1,
        "not one line: {:?}",
        o.stdout
    );
    let v: Value = serde_json::from_str(&o.stdout).expect("valid JSON");
    for k in [
        "schema",
        "tool",
        "version",
        "command",
        "status",
        "exit_code",
        "result",
        "diagnostics",
    ] {
        assert!(v.get(k).is_some(), "key {k} missing: {v}");
    }
    assert_eq!(v["exit_code"].as_i64(), Some(i64::from(o.code)));
    let status = match o.code {
        0 => "ok",
        2 => "usage",
        3 => "invalid",
        5 => "io",
        70 => "internal",
        other => panic!("unexpected exit code {other}"),
    };
    assert_eq!(v["status"], status);
    for d in v["diagnostics"].as_array().expect("diagnostics") {
        for k in [
            "severity",
            "code",
            "message",
            "location",
            "label",
            "notes",
            "help",
            "suggestion",
        ] {
            assert!(d.get(k).is_some(), "diagnostic key {k} missing: {d}");
        }
    }
    if !v["result"].is_null() {
        let r = &v["result"];
        for k in [
            "file",
            "dsl",
            "game",
            "valid",
            "stages",
            "errors",
            "warnings",
            "truncated",
            "counts",
        ] {
            assert!(r.get(k).is_some(), "result key {k} missing: {r}");
        }
        if let Some(c) = r["counts"].as_object() {
            assert_eq!(c.len(), 13, "{r}");
        }
        assert_eq!(r["valid"].as_bool(), Some(o.code == 0));
    }
    v
}

fn codes_of(v: &Value) -> Vec<String> {
    v["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .map(|d| d["code"].as_str().unwrap_or_default().to_owned())
        .collect()
}

// US-104 brief sections 2-4, example 1.
#[test]
fn valid_file_prints_ok_on_stdout_and_warnings_on_stderr() {
    let d = scratch();
    put(&d, "games/nim/nim.rsm", nim());
    let o = run_in(&d, &["check", "games/nim/nim.rsm"], None);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        o.stdout,
        "ok: games/nim/nim.rsm is valid with 1 warning (game `nim`, dsl 0)\n"
    );
    assert_eq!(
        o.stderr,
        "warning[W2101]: unresolved assumption `A1`\n  --> games/nim/nim.rsm:61:5\n   |\n61 |     @assume A1 \"A player may not pass. The rules never mention passing.\"\n   |     ^^^^^^^^^^ not confirmed yet\n   |\n   = note: it applies to `choose` at line 62\n   = help: delete this line to confirm it, or change the rule below it\n"
    );
    let q = run_in(&d, &["check", "-q", "games/nim"], None);
    assert_eq!((q.code, q.stdout.as_str(), q.stderr.as_str()), (0, "", ""));
    let v = run_in(&d, &["check", "-v", "games/nim/nim.rsm"], None);
    assert_eq!(v.code, 0);
    assert!(
        v.stdout
            .lines()
            .nth(1)
            .is_some_and(|l| l.starts_with("  ") && l.contains("4 params")),
        "{}",
        v.stdout
    );
}

// Brief example 5 and 13, word for word: several errors, merged repeats,
// errors before warnings, footer.
#[test]
fn brief_examples_5_and_13_word_for_word() {
    let d = scratch();
    let nim = replace_line(
        &replace_line(
            &replace_line(
                &nim(),
                44,
                "  zone heap per heap_name { visibility: owner }",
            ),
            62,
            "    choose: take, take",
        ),
        79,
        "    when: count(taken)",
    );
    put(&d, "games/nim/nim.rsm", nim);
    let o = run_in(&d, &["check", "games/nim/nim.rsm"], None);
    assert_eq!(o.code, 3);
    assert_eq!(o.stdout, "");
    let expected5 = "error[E2011]: `owner` visibility needs a zone `per player`
  --> games/nim/nim.rsm:44:41
   |
44 |   zone heap per heap_name { visibility: owner }
   |                                         ^^^^^ `heap` is `per heap_name`
   |
   = help: use `public` or `hidden`, or declare the zone `per player`

error[E2024]: `take` is listed twice in step `main`
  --> games/nim/nim.rsm:62:19
   |
62 |     choose: take, take
   |                   ^^^^ second `take`
   |
   = help: remove the second `take`

error[E2008]: expected `bool`, found `int`
  --> games/nim/nim.rsm:79:11
   |
79 |     when: count(taken)
   |           ^^^^^^^^^^^^ `when` needs a condition, this is a number
   |
   = help: compare the number, for example `count(taken) > 0`

warning[W2101]: unresolved assumption `A1`
  --> games/nim/nim.rsm:61:5
   |
61 |     @assume A1 \"A player may not pass. The rules never mention passing.\"
   |     ^^^^^^^^^^ not confirmed yet
   |
   = note: it applies to `choose` at line 62
   = help: delete this line to confirm it, or change the rule below it

error: 3 errors, 1 warning in games/nim/nim.rsm
";
    assert_eq!(o.stderr, expected5);
    put(
        &d,
        "games/war/war.rsm",
        replace_line(&war(), 34, "  zone piles per player {"),
    );
    let o = run_in(&d, &["check", "games/war/war.rsm"], None);
    assert_eq!(o.code, 3);
    assert!(
        o.stderr.starts_with(
            "error[E2003]: unknown zone `pile`
  --> games/war/war.rsm:49:24
   |
49 |   deal all from box to pile
   |                        ^^^^ no zone with this name
   |
   = note: also used at lines 64, 70, 74, 79, 89 and 102
   = help: did you mean `piles`? (declared at line 34)
"
        ),
        "{}",
        o.stderr
    );
    assert!(
        o.stderr
            .ends_with("\nerror: 1 error, 1 warning in games/war/war.rsm\n"),
        "{}",
        o.stderr
    );
    // Its JSON has the other places in `related` (orchestrator decision 1).
    let v = envelope(&run_in(&d, &["check", "--json", "games/war/war.rsm"], None));
    let related: Vec<i64> = v["diagnostics"][0]["related"]
        .as_array()
        .expect("related")
        .iter()
        .map(|l| l["line"].as_i64().unwrap_or(0))
        .collect();
    assert_eq!(related, [64, 70, 74, 79, 89, 102]);
}

// Brief section 9: missing file, directory with 0, 1 and 2 files, `.`.
#[test]
fn input_paths() {
    let d = scratch();
    put(&d, "games/nim/nim.rsm", nim());
    let o = run_in(&d, &["check", "games/nim/nimm.rsm"], None);
    assert_eq!(o.code, 5);
    assert_eq!(
        o.stderr,
        "error[E5002]: cannot read `games/nim/nimm.rsm`\n  = note: the file does not exist\n  = help: did you mean `games/nim/nim.rsm`?\n"
    );
    let o = run_in(&d, &["check", "games/nim/zzzzzzzz.rsm"], None);
    assert_eq!(o.code, 5);
    assert!(
        !o.stderr.contains("os error") && o.stderr.contains("= help: check the path"),
        "{}",
        o.stderr
    );

    // A directory with no `.rsm` (a subdirectory does not count).
    let o = run_in(&d, &["check", "games"], None);
    assert_eq!(o.code, 5);
    assert!(
        o.stderr
            .starts_with("error[E5003]: no rules file in `games`\n"),
        "{}",
        o.stderr
    );
    assert!(
        o.stderr
            .contains("= help: pass a file, for example `rulesmith check games/nim/nim.rsm`"),
        "{}",
        o.stderr
    );
    let empty = d.join("empty");
    fs::create_dir_all(&empty).expect("mkdir");
    let o = run_in(&empty, &["check"], None);
    assert_eq!(o.code, 5);
    assert!(
        o.stderr
            .starts_with("error[E5003]: no rules file in the current directory\n"),
        "{}",
        o.stderr
    );

    // One file: the displayed path is the directory plus `/name`, with `/`.
    let o = run_in(&d, &["check", "games/nim"], None);
    assert_eq!(o.code, 0);
    assert!(
        o.stdout.starts_with("ok: games/nim/nim.rsm is valid"),
        "{}",
        o.stdout
    );
    let o = run_in(&d.join("games").join("nim"), &["check"], None);
    assert_eq!(o.code, 0);
    assert!(o.stdout.starts_with("ok: nim.rsm is valid"), "{}", o.stdout);
    let v = envelope(&run_in(
        &d.join("games").join("nim"),
        &["check", "--json"],
        None,
    ));
    assert_eq!(v["result"]["file"], "nim.rsm");

    // Two files: E0009, exit 2, alphabetical list.
    put(&d, "games/nim/nim_misere.rsm", nim());
    let o = run_in(&d, &["check", "games/nim"], None);
    assert_eq!(o.code, 2);
    assert_eq!(
        o.stderr,
        "error[E0009]: `games/nim` holds 2 rules files\n  = note: found `nim.rsm` and `nim_misere.rsm`\n  = help: pass one of them, for example `rulesmith check games/nim/nim.rsm`\n"
    );
    let v = envelope(&run_in(&d, &["check", "--json", "games/nim"], None));
    assert!(v["result"].is_null());
    assert_eq!(codes_of(&v), ["E0009"]);
}

// Brief sections 1 and 9: a second argument, `--param` before US-105.
#[test]
fn usage_errors() {
    let d = scratch();
    put(&d, "x.rsm", nim());
    let o = run_in(&d, &["check", "x.rsm", "extra"], None);
    assert_eq!(o.code, 2);
    assert!(
        o.stderr
            .starts_with("error[E0008]: unexpected argument `extra`"),
        "{}",
        o.stderr
    );
    let o = run_in(&d, &["check", "--param", "max_take=5", "x.rsm"], None);
    assert_eq!(o.code, 2);
    assert!(o.stderr.starts_with("error[E0002]"), "{}", o.stderr);
    for args in [
        &["check", "--json", "x.rsm", "extra"][..],
        &["--json", "check", "--param", "a=1", "x.rsm"][..],
    ] {
        let v = envelope(&run_in(&d, args, None));
        assert!(v["result"].is_null(), "{v}");
    }
}

// Brief section 8: `--json` is one envelope for every kind of result.
#[test]
fn json_for_every_kind_of_result() {
    let d = scratch();
    put(&d, "ok.rsm", nim());
    put(
        &d,
        "warn/w.rsm",
        replace_line(
            &nim(),
            21,
            "  param max_take: int 1 to 20 = 3\n  param unused_p: int 1 to 2 = 1",
        ),
    );
    put(
        &d,
        "syntax.rsm",
        replace_line(&nim(), 69, "    require { count(heap(which)) = amount }"),
    );
    put(
        &d,
        "valid.rsm",
        replace_line(&nim(), 62, "    choose: tkae"),
    );
    put(&d, "v1.rsm", replace_line(&war(), 1, "dsl 1"));
    put(
        &d,
        "bad.rsm",
        [0x64u8, 0x73, 0x6c, 0x20, 0x30, 0x0a, 0xff, 0xfe],
    );
    put(&d, "empty.rsm", "");
    fs::create_dir_all(d.join("none")).expect("mkdir");
    let cases: &[(&[&str], i32)] = &[
        (&["check", "--json", "ok.rsm"], 0),
        (&["check", "--json", "warn"], 0),
        (&["check", "--json", "syntax.rsm"], 3),
        (&["check", "--json", "valid.rsm"], 3),
        (&["check", "--json", "v1.rsm"], 3),
        (&["check", "--json", "bad.rsm"], 3),
        (&["check", "--json", "empty.rsm"], 3),
        (&["check", "--json", "missing.rsm"], 5),
        (&["check", "--json", "none"], 5),
        (&["--json", "check", "-q", "valid.rsm"], 3),
        (&["check", "--json", "-v", "ok.rsm"], 0),
    ];
    for (args, code) in cases {
        let o = run_in(&d, args, None);
        assert_eq!(o.code, *code, "{args:?}: {}{}", o.stdout, o.stderr);
        let v = envelope(&o);
        assert_eq!(v["command"], "check", "{args:?}");
        if *code == 5 {
            assert!(v["result"].is_null(), "{args:?}");
        } else {
            assert!(!v["result"].is_null(), "{args:?}");
        }
    }
    let v = envelope(&run_in(&d, &["check", "--json", "syntax.rsm"], None));
    assert_eq!(v["result"]["stages"]["validate"], "skipped");
    assert!(v["result"]["counts"].is_null());
    let v = envelope(&run_in(&d, &["check", "--json", "v1.rsm"], None));
    assert_eq!(v["result"]["dsl"], 1);
    assert_eq!(codes_of(&v), ["E1001"]);
    let v = envelope(&run_in(&d, &["check", "--json", "warn"], None));
    assert_eq!(v["result"]["file"], "warn/w.rsm");
    // Warnings in the order of the file: W2102 (line 22) before W2101 (61).
    assert_eq!(codes_of(&v), ["W2102", "W2101"]);
}

// Orchestrator decision 3: `check -` reads stdin, the file is `<stdin>`.
#[test]
fn stdin() {
    let d = scratch();
    let o = run_in(&d, &["check", "-"], Some(nim().as_bytes()));
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.starts_with("ok: <stdin> is valid with 1 warning"),
        "{}",
        o.stdout
    );
    assert!(o.stderr.contains("--> <stdin>:61:5"), "{}", o.stderr);
    let o = run_in(
        &d,
        &["check", "--json", "-"],
        Some(replace_line(&nim(), 62, "    choose: tkae").as_bytes()),
    );
    assert_eq!(o.code, 3);
    let v = envelope(&o);
    assert_eq!(v["result"]["file"], "<stdin>");
    assert_eq!(v["diagnostics"][0]["location"]["file"], "<stdin>");
    let o = run_in(&d, &["check", "-"], Some(&[0xc3, 0x28][..]));
    assert_eq!(o.code, 3);
}

// Orchestrator decision 5: `--ast` prints the AST only when the parser
// accepted the file; with `--json` it goes to `result.ast`.
#[test]
fn ast_output() {
    let d = scratch();
    put(&d, "ok.rsm", nim());
    put(
        &d,
        "bad.rsm",
        replace_line(&nim(), 69, "    require { count(heap(which)) = amount }"),
    );
    put(
        &d,
        "invalid.rsm",
        replace_line(&nim(), 62, "    choose: tkae"),
    );
    let o = run_in(&d, &["check", "--ast", "ok.rsm"], None);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let ast: Value = serde_json::from_str(o.stdout.trim_end()).expect("the AST is JSON");
    assert_eq!(ast["dsl"], 0);
    assert_eq!(ast["game"]["name"], "nim");
    let o = run_in(&d, &["check", "--ast", "bad.rsm"], None);
    assert_eq!(o.code, 3);
    assert_eq!(o.stdout, "", "no AST after a syntax error");
    assert!(o.stderr.contains("E1012"));
    // A file that parses but does not validate: exit 3 all the same.
    let o = run_in(&d, &["check", "--ast", "invalid.rsm"], None);
    assert_eq!(o.code, 3);
    let v = envelope(&run_in(&d, &["check", "--ast", "--json", "ok.rsm"], None));
    assert_eq!(v["result"]["ast"]["game"]["name"], "nim");
    let v = envelope(&run_in(&d, &["check", "--json", "--ast", "bad.rsm"], None));
    assert!(v["result"].get("ast").is_none_or(Value::is_null), "{v}");
}

// Brief sections 5 and 11: 20 diagnostics in text, `--verbose` shows all,
// JSON has all; at most 100 errors are collected.
#[test]
fn limits_of_20_and_100() {
    let d = scratch();
    let inv: Vec<String> = (0..25)
        .map(|i| format!("  invariant i{i}: unknown{i} == 0"))
        .collect();
    put(
        &d,
        "many.rsm",
        replace_line(
            &nim(),
            86,
            &format!(
                "  invariant supply_empty_after_setup: count(supply) == 0\n{}",
                inv.join("\n")
            ),
        ),
    );
    let o = run_in(&d, &["check", "many.rsm"], None);
    assert_eq!(o.code, 3);
    assert_eq!(o.stderr.matches("error[E2002]").count(), 20, "{}", o.stderr);
    assert!(
        !o.stderr.contains("warning["),
        "warnings go first when the limit cuts"
    );
    assert!(o.stderr.contains("\nnote: 5 more errors and 1 more warning not shown; rerun with `--verbose` to see\n      them\n"), "{}", o.stderr);
    assert!(
        o.stderr
            .ends_with("\nerror: 25 errors, 1 warning in many.rsm\n"),
        "{}",
        o.stderr
    );
    let o = run_in(&d, &["check", "-v", "many.rsm"], None);
    assert_eq!(o.stderr.matches("error[E2002]").count(), 25);
    assert!(!o.stderr.contains("not shown"));
    let v = envelope(&run_in(&d, &["check", "--json", "many.rsm"], None));
    assert_eq!(v["diagnostics"].as_array().map(Vec::len), Some(26));
    assert_eq!(v["result"]["errors"], 25);
    assert_eq!(v["result"]["truncated"], false);

    let inv: Vec<String> = (0..150)
        .map(|i| format!("  invariant i{i}: unknown{i} == 0"))
        .collect();
    put(
        &d,
        "huge.rsm",
        replace_line(
            &nim(),
            86,
            &format!(
                "  invariant supply_empty_after_setup: count(supply) == 0\n{}",
                inv.join("\n")
            ),
        ),
    );
    let o = run_in(&d, &["check", "huge.rsm"], None);
    assert_eq!(o.code, 3);
    assert!(
        o.stderr.contains("\nnote: stopped after 100 errors\n"),
        "{}",
        o.stderr
    );
    assert!(
        o.stderr
            .ends_with("\nerror: 100 errors, 1 warning in huge.rsm\n"),
        "{}",
        &o.stderr[o.stderr.len().saturating_sub(300)..]
    );
    let v = envelope(&run_in(&d, &["check", "--json", "huge.rsm"], None));
    assert_eq!(v["result"]["errors"], 100);
    assert_eq!(v["result"]["truncated"], true);
    // `--quiet`: only errors, the footer counts only errors.
    let o = run_in(&d, &["check", "-q", "huge.rsm"], None);
    assert!(!o.stderr.contains("warning["));
    assert!(
        o.stderr.ends_with("\nerror: 100 errors in huge.rsm\n"),
        "{}",
        &o.stderr[o.stderr.len().saturating_sub(300)..]
    );
}

// Brief section 6 and criterion 9: notes, help and footer fit in 80
// columns; no trailing spaces; the first line of stderr is an error when
// there is one (example 14B).
#[test]
fn text_layout() {
    let d = scratch();
    put(
        &d,
        "games/war/war.rsm",
        replace_line(
            &war(),
            102,
            "  invariant cards_in_piles: sum(count(pile(p)) + count(battle(p)) for p in players) + count(box) + count(discard_pile) == 52",
        ),
    );
    put(
        &d,
        "tab.rsm",
        replace_line(&war(), 95, "\t\twhen: turns >= max_turn"),
    );
    let o = run_in(&d, &["check", "games/war/war.rsm"], None);
    assert!(o.stderr.contains("    = help: declare `zone discard_pile` in `zones`, or use one of: `box`,\n            `pile`, `battle`\n"), "{}", o.stderr);
    assert!(
        o.stderr
            .contains("102 | ... for p in players) + count(box) + count(discard_pile) == 52\n"),
        "{}",
        o.stderr
    );
    for l in o.stderr.lines() {
        assert!(!l.ends_with(' '), "trailing space: {l:?}");
        if l.trim_start().starts_with("= ") || l.starts_with("note:") || l.starts_with("error:") {
            assert!(l.chars().count() <= 80, "over 80 columns: {l:?}");
        }
    }
    let o = run_in(&d, &["check", "tab.rsm"], None);
    assert!(o.stderr.starts_with("error[E2002]: unknown name `max_turn`\n  --> tab.rsm:95:18\n   |\n95 |         when: turns >= max_turn\n   |                        ^^^^^^^^ not declared\n"), "{}", o.stderr);
}

// Brief section 6: BOM and CRLF do not change what `check` prints.
#[test]
fn bom_and_crlf_give_the_same_output() {
    let d = scratch();
    let mutated = replace_line(&nim(), 71, "      move amount from heap(which) to taknen");
    put(&d, "a/x.rsm", &mutated);
    put(&d, "b/x.rsm", mutated.replace('\n', "\r\n"));
    put(&d, "c/x.rsm", format!("\u{feff}{mutated}"));
    let a = run_in(&d, &["check", "a/x.rsm"], None);
    for other in ["b", "c"] {
        let o = run_in(&d, &["check", &format!("{other}/x.rsm")], None);
        assert_eq!(o.code, a.code);
        assert_eq!(
            o.stderr.replace(&format!("{other}/x.rsm"), "a/x.rsm"),
            a.stderr,
            "{other}"
        );
    }
}

// Brief example 10: a comment in Windows-1250 is E1003 at the first bad byte.
#[test]
fn windows_1250_comment() {
    let d = scratch();
    let mut bytes = Vec::new();
    for (i, line) in war().split('\n').enumerate() {
        if i > 0 {
            bytes.push(b'\n');
        }
        if i + 1 == 19 {
            bytes.extend_from_slice(b"  // Kolory nie ma\xb9 znaczenia w Wojnie.");
        } else {
            bytes.extend_from_slice(line.as_bytes());
        }
    }
    put(&d, "games/war/war.rsm", bytes);
    let o = run_in(&d, &["check", "games/war/war.rsm"], None);
    assert_eq!(o.code, 3);
    assert_eq!(
        o.stderr,
        "error[E1003]: the file is not valid UTF-8\n  --> games/war/war.rsm:19:19\n   |\n19 |   // Kolory nie ma\\xB9 znaczenia w Wojnie.\n   |                   ^^^^ byte 0xB9 is not UTF-8\n   |\n   = note: the file may be saved in another encoding, such as Windows-1250\n   = help: save the file as UTF-8\n"
    );
}

// N-8, brief criterion 16: no input ends in a panic (70 or 101).
#[test]
fn odd_files_do_not_crash() {
    let d = scratch();
    let png = [
        0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d,
    ];
    put(&d, "png.rsm", png);
    put(&d, "bom.rsm", "\u{feff}");
    put(
        &d,
        "long.rsm",
        format!(
            "dsl 0\n\n// {}\ngame x {{\n  title: \"{}\"\n}}\n",
            "a".repeat(10_000),
            "b".repeat(10_000)
        ),
    );
    put(
        &d,
        "deep.rsm",
        format!(
            "dsl 0\n\ngame g {{\n  title: \"G\"\n}}\n\ninvariants {{\n  invariant i: {}1{} == 1\n}}\n",
            "(".repeat(500),
            ")".repeat(500)
        ),
    );
    put(
        &d,
        "notes.txt",
        "Nim for two players. Take 1 to 3 stones.\n",
    );
    for f in ["png.rsm", "bom.rsm", "long.rsm", "deep.rsm", "notes.txt"] {
        let o = run_in(&d, &["check", f], None);
        assert_eq!(o.code, 3, "{f}: {}", o.stderr);
        let o = run_in(&d, &["check", "--json", f], None);
        assert_eq!(o.code, 3, "{f}");
        envelope(&o);
    }
    let o = run_in(&d, &["check", "notes.txt"], None);
    assert!(
        o.stderr
            .contains("= note: `notes.txt` does not end in `.rsm`; is it a rules file?"),
        "{}",
        o.stderr
    );
}

// Orchestrator's decision of US-102 (M1 log): the parser reports only its
// first syntax error; the brief (section 5, section 11 "25 bledow skladni")
// will be brought in line. So 25 syntax errors give one diagnostic, and the
// limit of 20 with its footer applies to validation errors.
#[test]
fn syntax_errors_on_several_lines_are_all_collected() {
    let d = scratch();
    let lines: Vec<String> = (0..25)
        .map(|i| format!("  param p{i}: int 1 to 2 = 1;"))
        .collect();
    put(
        &d,
        "many.rsm",
        replace_line(
            &nim(),
            21,
            &format!("  param max_take: int 1 to 20 = 3\n{}", lines.join("\n")),
        ),
    );
    let v = envelope(&run_in(&d, &["check", "--json", "many.rsm"], None));
    assert_eq!(v["result"]["errors"], 1, "{}", codes_of(&v).join(" "));
    assert_eq!(v["result"]["stages"]["validate"], "skipped");
    let o = run_in(&d, &["check", "many.rsm"], None);
    assert_eq!(o.stderr.matches("error[E1014]").count(), 1, "{}", o.stderr);
    assert!(!o.stderr.contains("not shown"), "{}", o.stderr);
    // 25 validation errors: 20 shown, the footer counts the rest.
    let invariants: Vec<String> = (0..25)
        .map(|i| format!("  invariant i{i}: count(supply) == unknown_{i}"))
        .collect();
    put(
        &d,
        "many.rsm",
        replace_line(&nim(), 85, &invariants.join("\n")),
    );
    let v = envelope(&run_in(&d, &["check", "--json", "many.rsm"], None));
    assert_eq!(v["result"]["errors"], 25, "{}", codes_of(&v).join(" "));
    let o = run_in(&d, &["check", "many.rsm"], None);
    assert_eq!(o.stderr.matches("error[E2002]").count(), 20, "{}", o.stderr);
    assert!(
        o.stderr
            .contains("\nnote: 5 more errors and 1 more warning not shown;"),
        "{}",
        o.stderr
    );
}

// Brief example 16: a file with only a BOM, blank lines or comments has the
// note `the file has no code, only comments and blank lines`.
#[test]
fn bom_only_file_has_the_no_code_note() {
    let d = scratch();
    put(&d, "bom.rsm", "\u{feff}");
    put(&d, "comments.rsm", "// just a comment\n\n");
    for f in ["bom.rsm", "comments.rsm"] {
        let o = run_in(&d, &["check", f], None);
        assert_eq!(o.code, 3);
        assert!(
            o.stderr
                .contains("= note: the file has no code, only comments and blank lines"),
            "{f}: {}",
            o.stderr
        );
    }
}

// US-004 colour rules, brief criterion 15.
#[test]
fn colour() {
    let d = scratch();
    put(&d, "x.rsm", replace_line(&nim(), 62, "    choose: tkae"));
    let plain = run_in(&d, &["check", "x.rsm"], None);
    assert!(!plain.stderr.contains('\u{1b}'));
    let coloured = run_in(&d, &["check", "--color", "always", "x.rsm"], None);
    assert!(coloured.stderr.contains("\u{1b}["));
    let mut stripped = String::new();
    let mut chars = coloured.stderr.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c2 in chars.by_ref() {
                if c2.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            stripped.push(c);
        }
    }
    assert_eq!(stripped, plain.stderr);
}

// Brief section 1: the help of `check`.
#[test]
fn help_of_check() {
    let o = run_in(
        Path::new(env!("CARGO_TARGET_TMPDIR")),
        &["check", "--help"],
        None,
    );
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("Arguments:\n  [PATH]"), "{}", o.stdout);
    assert!(o.stdout.contains("Exit codes: 0 valid"), "{}", o.stdout);
    assert!(o.stdout.lines().all(|l| l.chars().count() <= 80));
    let o = run_in(Path::new(env!("CARGO_TARGET_TMPDIR")), &["--help"], None);
    let line = o
        .stdout
        .lines()
        .find(|l| l.trim_start().starts_with("check"))
        .expect("check in help");
    assert!(!line.contains("(planned)"), "{line}");
}

// Unix only: a file without read permission (root reads it anyway, so the
// test is skipped for root).
#[cfg(unix)]
#[test]
fn permission_denied() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch();
    put(&d, "x.rsm", nim());
    let p = d.join("x.rsm");
    fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).expect("chmod");
    if fs::read(&p).is_ok() {
        return; // running as root
    }
    let o = run_in(&d, &["check", "x.rsm"], None);
    assert_eq!(o.code, 5);
    assert!(
        o.stderr.contains("= note: permission denied") && !o.stderr.contains("os error"),
        "{}",
        o.stderr
    );
}
