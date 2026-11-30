//! US-104 acceptance tests: `rulesmith check`, run as a real process.
//!
//! The expected texts are read from the console blocks of the brief
//! (`docs/ux/US-104.md`), so a test fails when the output and the brief
//! disagree. Each example runs in a scratch directory that holds the
//! mutated corpus file at the path the brief uses (`games/nim/nim.rsm`).
//!
//! US-104 D-6 D-7 D-9 N-8 T-3 T-4

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_rulesmith");

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).expect("repo file")
}

fn nim() -> String {
    read("games/nim/nim.rsm")
}

fn war() -> String {
    read("games/war/war.rsm")
}

fn brief() -> String {
    read("docs/ux/US-104.md")
}

/// The `n`-th (from 0) console block after the first line that starts with
/// `heading`.
fn block(heading: &str, n: usize) -> Vec<String> {
    let text = brief();
    let start = text
        .lines()
        .position(|l| l.starts_with(heading))
        .unwrap_or_else(|| panic!("no `{heading}` in the brief"));
    let lines: Vec<&str> = text.lines().skip(start).collect();
    let mut found = 0;
    let mut i = 0;
    while i < lines.len() {
        if lines[i] == "```console" {
            let body: Vec<String> = lines[i + 1..]
                .iter()
                .take_while(|l| **l != "```")
                .map(|l| (*l).to_owned())
                .collect();
            if found == n {
                return body;
            }
            found += 1;
        }
        i += 1;
    }
    panic!("no console block {n} after `{heading}`")
}

/// The output of the command `$ rulesmith ...` that starts at line `from`
/// of the block, up to the next `$ ` line.
fn output(block: &[String], command: &str) -> String {
    let start = block
        .iter()
        .position(|l| l == &format!("$ {command}"))
        .unwrap_or_else(|| panic!("no `$ {command}` in {block:#?}"));
    let mut out = String::new();
    for l in block[start + 1..]
        .iter()
        .take_while(|l| !l.starts_with("$ "))
    {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// A scratch directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("us104")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, bytes).expect("write");
}

fn mutate(src: &str, line: usize, new: &str) -> String {
    let mut out: Vec<&str> = src.split('\n').collect();
    out[line - 1] = new;
    out.join("\n")
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run_in(dir: &Path, args: &[&str]) -> Run {
    run_full(dir, args, &[], None)
}

fn run_full(dir: &Path, args: &[&str], env: &[(&str, &str)], stdin: Option<&[u8]>) -> Run {
    let mut cmd = Command::new(BIN);
    cmd.args(args).current_dir(dir);
    for var in ["NO_COLOR", "TERM", "RUST_BACKTRACE", "RULESMITH_TEST_PANIC"] {
        cmd.env_remove(var);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("rulesmith starts");
    if let Some(bytes) = stdin {
        use std::io::Write;
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(bytes)
            .expect("write stdin");
    }
    let out: Output = child.wait_with_output().expect("rulesmith ends");
    Run {
        code: out.status.code().expect("exit code"),
        stdout: String::from_utf8(out.stdout).expect("UTF-8 stdout"),
        stderr: String::from_utf8(out.stderr).expect("UTF-8 stderr"),
    }
}

/// Runs `rulesmith check <file>` on one mutated corpus file at its brief
/// path and compares stderr with the console block of `heading`.
fn example(name: &str, rel: &str, content: &[u8], heading: &str) -> Run {
    let dir = scratch(name);
    put(&dir, rel, content);
    let r = run_in(&dir, &["check", rel]);
    let want = output(&block(heading, 0), &format!("rulesmith check {rel}"));
    let want = want.split("$ echo").next().unwrap_or_default().to_owned();
    assert_eq!(r.stderr, want, "{heading}\n--- got:\n{}", r.stderr);
    assert_eq!(r.stdout, "", "{heading}: stdout");
    assert_eq!(r.code, 3, "{heading}: exit code");
    r
}

/// The JSON of `--json` with `related: []` taken out of each diagnostic,
/// for comparison with the brief, which predates `related`.
fn without_related(line: &str) -> Value {
    let mut v: Value = serde_json::from_str(line).expect("JSON");
    if let Some(ds) = v["diagnostics"].as_array_mut() {
        for d in ds {
            let related = d
                .as_object_mut()
                .and_then(|o| o.remove("related"))
                .expect("related key");
            assert_eq!(related, Value::Array(Vec::new()));
        }
    }
    v
}

// US-104 D-6 T-4: example 1, Nim passes with its one warning, exit code 0.
#[test]
fn us104_example_1_nim_is_valid() {
    let dir = scratch("ex1");
    put(&dir, "games/nim/nim.rsm", nim().as_bytes());
    let r = run_in(&dir, &["check", "games/nim/nim.rsm"]);
    let want = output(
        &block("### Przykład 1.", 0),
        "rulesmith check games/nim/nim.rsm",
    );
    let (first, rest) = want.split_once('\n').expect("two parts");
    assert_eq!(r.stdout, format!("{first}\n"));
    assert_eq!(r.stderr, rest);
    assert_eq!(r.code, 0);
    // Through the directory, too (section 9, "Katalog z jednym plikiem").
    let r = run_in(&dir, &["check", "games/nim"]);
    assert_eq!(r.stdout, format!("{first}\n"));
    assert_eq!(r.code, 0);
}

// US-104: example 2, War with `--quiet` and `--verbose`.
#[test]
fn us104_example_2_quiet_and_verbose() {
    let dir = scratch("ex2");
    put(&dir, "games/war/war.rsm", war().as_bytes());
    let r = run_in(&dir, &["check", "-q", "games/war"]);
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "", ""));
    let r = run_in(&dir, &["check", "-v", "games/war"]);
    let want = output(&block("### Przykład 2.", 0), "rulesmith check -v games/war");
    let lines: Vec<&str> = want.lines().collect();
    let stdout: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(stdout.len(), 4, "{}", r.stdout);
    assert_eq!(stdout[..3], lines[..3]);
    assert!(stdout[3].starts_with("  checked in ") && stdout[3].ends_with(" ms"));
    let stderr: String = lines[4..].iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(r.stderr, stderr);
    assert_eq!(r.code, 0);
}

// US-104: examples 3 to 16 give exactly the text of the brief.
#[test]
fn us104_examples_3_to_9_exact_text() {
    let nim = nim();
    let war = war();
    example(
        "ex3",
        "games/nim/nim.rsm",
        mutate(&nim, 69, "    require { count(heap(which)) = amount }").as_bytes(),
        "### Przykład 3.",
    );
    example(
        "ex4",
        "games/nim/nim.rsm",
        mutate(&nim, 71, "      move amount from heap(which) to taknen").as_bytes(),
        "### Przykład 4.",
    );
    let ex5 = mutate(&nim, 44, "  zone heap per heap_name { visibility: owner }");
    let ex5 = mutate(&ex5, 62, "    choose: take, take");
    let ex5 = mutate(&ex5, 79, "    when: count(taken)");
    example(
        "ex5",
        "games/nim/nim.rsm",
        ex5.as_bytes(),
        "### Przykład 5.",
    );
    example(
        "ex6",
        "games/war/war.rsm",
        mutate(&war, 72, "      } elif theirs > mine {").as_bytes(),
        "### Przykład 6.",
    );
    example(
        "ex7",
        "games/war/war.rsm",
        mutate(&war, 43, "    ordered: false").as_bytes(),
        "### Przykład 7.",
    );
    example(
        "ex8",
        "games/war/war.rsm",
        mutate(&war, 1, "dsl 1").as_bytes(),
        "### Przykład 8.",
    );
    let ex9 = nim.trim_end().strip_suffix('}').expect("brace").to_owned();
    example(
        "ex9",
        "games/nim/nim.rsm",
        ex9.as_bytes(),
        "### Przykład 9.",
    );
}

// US-104: examples 10 to 14.
#[test]
fn us104_examples_10_to_14_exact_text() {
    let nim = nim();
    let war = war();
    let mut ex10 = mutate(&war, 19, "  // Kolory nie maXX znaczenia w Wojnie.").into_bytes();
    let at = ex10.windows(2).position(|w| w == b"XX").expect("XX");
    ex10.splice(at..at + 2, [0xB9u8]);
    example("ex10", "games/war/war.rsm", &ex10, "### Przykład 10.");
    example(
        "ex11",
        "games/war/war.rsm",
        mutate(
            &war,
            102,
            "  invariant cards_in_piles: sum(count(pile(p)) + count(battle(p)) for p in players) + count(box) + count(discard_pile) == 52",
        )
        .as_bytes(),
        "### Przykład 11.",
    );
    example(
        "ex13",
        "games/war/war.rsm",
        mutate(&war, 34, "  zone piles per player {").as_bytes(),
        "### Przykład 13.",
    );
    example(
        "ex14a",
        "games/nim/nim.rsm",
        mutate(&nim, 7, "  title: \"Nim – wersja Ździsława\";").as_bytes(),
        "### Przykład 14.",
    );
    // 14B is the second console block of example 14.
    let dir = scratch("ex14b");
    put(
        &dir,
        "games/war/war.rsm",
        mutate(&war, 95, "\t\twhen: turns >= max_turn").as_bytes(),
    );
    let r = run_in(&dir, &["check", "games/war/war.rsm"]);
    let want = output(
        &block("### Przykład 14.", 1),
        "rulesmith check games/war/war.rsm",
    );
    assert_eq!(r.stderr, want);
    assert_eq!(r.code, 3);
}

// US-104: example 12, a span over three lines; the brief elides the
// warning that follows.
#[test]
fn us104_example_12_multi_line_span() {
    let war = war();
    let ex12 = mutate(
        &war,
        102,
        "  invariant cards_in_piles: sum(\n    count(pile(p)) for p in players\n  )",
    );
    let dir = scratch("ex12");
    put(&dir, "games/war/war.rsm", ex12.as_bytes());
    let r = run_in(&dir, &["check", "games/war/war.rsm"]);
    let want = output(
        &block("### Przykład 12.", 0),
        "rulesmith check games/war/war.rsm",
    );
    let head = want.split("warning[W2101]: ...").next().expect("head");
    assert!(r.stderr.starts_with(head), "--- got:\n{}", r.stderr);
    assert!(
        r.stderr
            .ends_with("error: 1 error, 1 warning in games/war/war.rsm\n")
    );
    assert_eq!(r.code, 3);
}

// US-104: examples 15 and 16, files that are not rules files.
#[test]
fn us104_examples_15_and_16() {
    let dir = scratch("ex15");
    put(
        &dir,
        "notes.txt",
        b"Nim for two players. Take 1 to 3 stones.\n",
    );
    let r = run_in(&dir, &["check", "notes.txt"]);
    let want = output(&block("### Przykład 15.", 0), "rulesmith check notes.txt");
    assert_eq!(r.stderr, want.split("$ echo").next().unwrap_or_default());
    assert_eq!(r.code, 3);
    let dir = scratch("ex16");
    put(&dir, "games/empty.rsm", b"");
    let r = run_in(&dir, &["check", "games/empty.rsm"]);
    let want = output(
        &block("### Przykład 16.", 0),
        "rulesmith check games/empty.rsm",
    );
    assert_eq!(r.stderr, want);
    assert_eq!(r.code, 3);
    // Only a BOM: the same, with the other note.
    put(&dir, "games/bom.rsm", b"\xef\xbb\xbf\n// x\n");
    let r = run_in(&dir, &["check", "--json", "games/bom.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(
        v["diagnostics"][0]["notes"][0],
        "the file has no code, only comments and blank lines"
    );
    assert_eq!(v["diagnostics"][0]["suggestion"]["replacement"], "dsl 0\n");
}

// US-104: the JSON examples of section 8 (with `related`, an extension the
// orchestrator added after the brief).
#[test]
fn us104_json_examples() {
    let dir = scratch("json");
    put(&dir, "games/war/war.rsm", war().as_bytes());
    let r = run_in(&dir, &["check", "--json", "games/war/war.rsm"]);
    let want = output(
        &block("### Wojna bez zmian", 0),
        "rulesmith check --json games/war/war.rsm",
    );
    let want_line = want.lines().next().expect("line");
    assert_eq!(
        without_related(&r.stdout),
        serde_json::from_str::<Value>(want_line).expect("brief JSON")
    );
    assert_eq!((r.code, r.stderr.as_str()), (0, ""));

    put(
        &dir,
        "games/nim/nim.rsm",
        mutate(&nim(), 69, "    require { count(heap(which)) = amount }").as_bytes(),
    );
    let r = run_in(&dir, &["check", "--json", "games/nim/nim.rsm"]);
    let want = output(
        &block("### Nim z `=` zamiast `==`", 0),
        "rulesmith check --json games/nim/nim.rsm",
    );
    let want_line = want.lines().next().expect("line");
    assert_eq!(
        without_related(&r.stdout),
        serde_json::from_str::<Value>(want_line).expect("brief JSON")
    );
    assert_eq!(r.code, 3);

    put(
        &dir,
        "games/war/war.rsm",
        mutate(&war(), 1, "dsl 1").as_bytes(),
    );
    let r = run_in(&dir, &["check", "--json", "games/war/war.rsm"]);
    let want = output(
        &block("### Nieznana wersja", 0),
        "rulesmith check --json games/war/war.rsm",
    );
    let expected: Value = serde_json::from_str(want.lines().next().expect("line")).expect("JSON");
    assert_eq!(without_related(&r.stdout), expected);

    let r = run_in(&dir, &["check", "--json", "games/nim/nimm.rsm"]);
    let want = output(
        &block("### Brak pliku", 0),
        "rulesmith check --json games/nim/nimm.rsm",
    );
    assert_eq!(
        without_related(&r.stdout),
        serde_json::from_str::<Value>(want.lines().next().expect("line")).expect("brief JSON")
    );
    assert_eq!(r.code, 5);
}

// US-104: the input errors of section 9.
#[test]
fn us104_input_errors() {
    let dir = scratch("input");
    put(&dir, "games/nim/nim.rsm", nim().as_bytes());
    let r = run_in(&dir, &["check", "games/nim/nimm.rsm"]);
    let want = output(
        &block("### Brak pliku", 1),
        "rulesmith check games/nim/nimm.rsm",
    );
    assert_eq!(r.stderr, want.split("$ echo").next().unwrap_or_default());
    assert_eq!(r.code, 5);
    assert!(!r.stderr.contains("os error"));

    let r = run_in(&dir, &["check", "games/zzz/far.rsm"]);
    assert_eq!(
        r.stderr,
        "error[E5002]: cannot read `games/zzz/far.rsm`\n  \
         = note: the file does not exist\n  \
         = help: check the path, or pass the directory that holds the `.rsm` file\n"
    );

    let r = run_in(&dir, &["check", "games"]);
    let want = output(&block("### Katalog bez pliku", 0), "rulesmith check games");
    assert_eq!(r.stderr, want.split("$ echo").next().unwrap_or_default());
    assert_eq!(r.code, 5);

    let empty = scratch("input-empty");
    let r = run_in(&empty, &["check"]);
    assert_eq!(
        r.stderr,
        "error[E5003]: no rules file in the current directory\n  \
         = note: a directory is checked through the one `.rsm` file directly inside it\n  \
         = help: pass the path of a `.rsm` file\n"
    );
    assert_eq!(r.code, 5);

    put(&dir, "games/nim/nim_misere.rsm", nim().as_bytes());
    let r = run_in(&dir, &["check", "games/nim"]);
    let want = output(
        &block("### Katalog z kilkoma plikami", 0),
        "rulesmith check games/nim",
    );
    assert_eq!(r.stderr, want.split("$ echo").next().unwrap_or_default());
    assert_eq!(r.code, 2);
    let r = run_in(&dir, &["check", "--json", "games/nim"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(
        (v["status"].as_str(), v["result"].is_null()),
        (Some("usage"), true)
    );
}

// US-104: the help of `check` (section 1), with the `--ast` flag of the
// orchestrator's decision 5.
#[test]
fn us104_help() {
    let dir = scratch("help");
    let r = run_in(&dir, &["check", "--help"]);
    let want = output(&block("### Pomoc polecenia", 0), "rulesmith check --help");
    let want = want
        .replace(
            "Options:\n",
            "Options:\n      --ast           Print the AST as JSON when the file parses\n",
        )
        // Orchestrator's decision 3 (stdin), named in the help since the
        // fix round.
        .replace(
            "Rules file (.rsm), or a directory with exactly one",
            "Rules file (.rsm), a directory with one, or - for stdin",
        );
    assert_eq!(r.stdout, want);
    for line in r.stdout.lines() {
        assert!(line.chars().count() <= 80, "{line}");
    }
    let r = run_in(&dir, &["--help"]);
    assert!(
        r.stdout
            .contains("  check      Parse and validate rules, run control scenarios\n")
    );
}

// US-104: the edge cases of section 11.
#[test]
fn us104_edge_cases() {
    let dir = scratch("edge");
    put(&dir, "games/nim/nim.rsm", nim().as_bytes());
    let r = run_in(&dir, &["check", "-q", "games/nim"]);
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "", ""));
    let r = run_in(&dir.join("games/nim"), &["check", "--json"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(v["result"]["file"], "nim.rsm");
    assert_eq!(r.code, 0);
    let r = run_in(&dir, &["check", "games/nim/nim.rsm", "extra"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .starts_with("error[E0008]: unexpected argument `extra`\n"),
        "{}",
        r.stderr
    );
    let r = run_in(&dir, &["check", "--param", "max_take=5", "games/nim"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .starts_with("error[E0002]: unknown option `--param`\n"),
        "{}",
        r.stderr
    );

    // CRLF and BOM change nothing.
    let plain = run_in(&dir, &["check", "games/nim/nim.rsm"]);
    let crlf = format!("\u{feff}{}", nim().replace('\n', "\r\n"));
    put(&dir, "games/nim/nim.rsm", crlf.as_bytes());
    let r = run_in(&dir, &["check", "games/nim/nim.rsm"]);
    assert_eq!(
        (r.code, &r.stdout, &r.stderr),
        (0, &plain.stdout, &plain.stderr)
    );
    let crlf_bad =
        mutate(&nim(), 71, "      move amount from heap(which) to taknen").replace('\n', "\r\n");
    put(&dir, "games/nim/nim.rsm", crlf_bad.as_bytes());
    let r = run_in(&dir, &["check", "games/nim/nim.rsm"]);
    assert!(
        r.stderr.contains("--> games/nim/nim.rsm:71:39\n"),
        "{}",
        r.stderr
    );
    assert!(!r.stderr.contains('\r'));

    // A binary file: E1003 at the first bad byte, nothing else.
    put(&dir, "img.png", b"\x89PNG\r\n\x1a\n\x00\x00");
    let r = run_in(&dir, &["check", "--json", "img.png"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(v["diagnostics"].as_array().map(Vec::len), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "E1003");
    assert_eq!(r.code, 3);

    // `dsl 01`, `dsl 0.1`, `dsl x`.
    for (header, dsl) in [
        ("dsl 01", Value::from(1)),
        ("dsl 0.1", Value::Null),
        ("dsl x", Value::Null),
    ] {
        put(&dir, "v.rsm", mutate(&nim(), 1, header).as_bytes());
        let r = run_in(&dir, &["check", "--json", "v.rsm"]);
        let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
        assert_eq!(v["result"]["dsl"], dsl, "{header}");
        assert_eq!(v["diagnostics"][0]["code"], "E1001", "{header}");
        assert_eq!(r.code, 3);
    }

    // A line of 10 000 characters does not panic and is cut in the quote.
    let long = format!(
        "  // {}\n  title: \"x\" {}",
        "x".repeat(10_000),
        "y".repeat(10_000)
    );
    put(&dir, "long.rsm", mutate(&nim(), 7, &long).as_bytes());
    let r = run_in(&dir, &["check", "long.rsm"]);
    assert_eq!(r.code, 3, "{}", r.stderr);
    assert!(
        r.stderr.lines().all(|l| l.chars().count() <= 120),
        "{}",
        r.stderr
    );
}

/// A file with `n` unknown names, all different, so nothing is merged.
fn many_errors(n: usize) -> String {
    let mut src = nim();
    let mut extra = String::from("invariants {\n");
    for i in 0..n {
        extra.push_str(&format!("  invariant i{i}: count(supply) == unknown_{i}\n"));
    }
    extra.push_str("}\n");
    src = src.replace(
        "invariants {\n  /// Setup places every stone, so the supply stays empty.\n  invariant supply_empty_after_setup: count(supply) == 0\n}\n",
        &extra,
    );
    src
}

// US-104: at most 20 diagnostics in text, all with `--verbose`, all in JSON.
#[test]
fn us104_limit_of_20_and_footer() {
    let dir = scratch("limit");
    put(&dir, "many.rsm", many_errors(25).as_bytes());
    let r = run_in(&dir, &["check", "many.rsm"]);
    assert_eq!(r.code, 3);
    assert_eq!(r.stderr.matches("error[E2002]").count(), 20);
    assert!(r.stderr.ends_with(
        "\nnote: 5 more errors and 1 more warning not shown; rerun with `--verbose` to see\n      them\nerror: 25 errors, 1 warning in many.rsm\n"
    ), "{}", r.stderr);
    let r = run_in(&dir, &["check", "-v", "many.rsm"]);
    assert_eq!(r.stderr.matches("error[E2002]").count(), 25);
    assert!(!r.stderr.contains("not shown"));
    let r = run_in(&dir, &["check", "--json", "many.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(v["diagnostics"].as_array().map(Vec::len), Some(26));
    assert_eq!(
        (
            v["result"]["errors"].as_u64(),
            v["result"]["warnings"].as_u64()
        ),
        (Some(25), Some(1))
    );
    assert_eq!(v["result"]["truncated"], false);
    // `--quiet`: errors only, and the summary counts errors only.
    let r = run_in(&dir, &["check", "-q", "many.rsm"]);
    assert!(!r.stderr.contains("warning"), "{}", r.stderr);
    assert!(r.stderr.ends_with("error: 25 errors in many.rsm\n"));

    put(&dir, "lots.rsm", many_errors(120).as_bytes());
    let r = run_in(&dir, &["check", "--json", "lots.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(v["result"]["truncated"], true);
    assert_eq!(v["result"]["errors"], 100);
    let r = run_in(&dir, &["check", "lots.rsm"]);
    assert!(
        r.stderr.contains("\nnote: stopped after 100 errors\n"),
        "{}",
        r.stderr
    );
}

// US-104: stdout carries the `ok:` line only, flushed before stderr.
#[test]
fn us104_stdout_and_stderr() {
    let dir = scratch("streams");
    put(&dir, "nim.rsm", nim().as_bytes());
    let r = run_in(&dir, &["check", "nim.rsm"]);
    assert_eq!(
        r.stdout,
        "ok: nim.rsm is valid with 1 warning (game `nim`, dsl 0)\n"
    );
    assert!(r.stderr.starts_with("warning[W2101]"));
    put(
        &dir,
        "bad.rsm",
        mutate(&nim(), 71, "      move amount from heap(which) to taknen").as_bytes(),
    );
    let r = run_in(&dir, &["check", "bad.rsm"]);
    assert_eq!(r.stdout, "");
    // The first line of stderr is an error, not the warning above it.
    assert!(r.stderr.starts_with("error[E2003]"));
}

// US-104 (orchestrator's decision 3): `check -` reads stdin as `<stdin>`.
#[test]
fn us104_check_reads_stdin() {
    let dir = scratch("stdin");
    let r = run_full(&dir, &["check", "-"], &[], Some(nim().as_bytes()));
    assert_eq!(
        r.stdout,
        "ok: <stdin> is valid with 1 warning (game `nim`, dsl 0)\n"
    );
    assert!(r.stderr.contains("  --> <stdin>:61:5\n"), "{}", r.stderr);
    assert_eq!(r.code, 0);
    let r = run_full(&dir, &["check", "-"], &[], Some(b"x"));
    assert!(r.stderr.starts_with("error[E1002]"));
    assert!(!r.stderr.contains("does not end in"));
    assert_eq!(r.code, 3);
}

// US-104 (orchestrator's decision 5): `--ast` prints the AST, also in JSON.
#[test]
fn us104_ast_output() {
    let dir = scratch("ast");
    put(&dir, "nim.rsm", nim().as_bytes());
    let r = run_in(&dir, &["check", "--ast", "nim.rsm"]);
    assert_eq!(r.code, 0);
    let ast: Value = serde_json::from_str(&r.stdout).expect("AST");
    let expected = serde_json::to_value(rs_dsl::parse(&nim()).expect("parses")).expect("JSON");
    assert_eq!(ast, expected);
    assert!(r.stderr.contains("W2101"));
    let r = run_in(&dir, &["check", "--ast", "--json", "nim.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert_eq!(v["result"]["ast"], expected);
    let r = run_in(&dir, &["check", "--json", "nim.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert!(v["result"].get("ast").is_none());
    put(&dir, "bad.rsm", b"dsl 1\n");
    let r = run_in(&dir, &["check", "--ast", "--json", "bad.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    assert!(v["result"]["ast"].is_null());
    let r = run_in(&dir, &["check", "--ast", "bad.rsm"]);
    assert_eq!((r.stdout.as_str(), r.code), ("", 3));
}

// US-104: color only on the palette's parts; the text without escapes is
// the same, and nothing is colored without a terminal or with NO_COLOR.
#[test]
fn us104_color() {
    let dir = scratch("color");
    put(
        &dir,
        "bad.rsm",
        mutate(&nim(), 71, "      move amount from heap(which) to taknen").as_bytes(),
    );
    let plain = run_in(&dir, &["check", "bad.rsm"]);
    assert!(!plain.stderr.contains('\u{1b}'));
    let r = run_full(&dir, &["check", "bad.rsm"], &[("NO_COLOR", "1")], None);
    assert!(!r.stderr.contains('\u{1b}'));
    let r = run_in(&dir, &["check", "--color", "always", "bad.rsm"]);
    assert!(r.stderr.contains("\u{1b}[1;31merror[E2003]\u{1b}[0m"));
    assert!(r.stderr.contains("\u{1b}[34m71\u{1b}[0m"), "{:?}", r.stderr);
    let stripped = strip_ansi(&r.stderr);
    assert_eq!(stripped, plain.stderr);
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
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

// US-104 T-3: every suggestion of the examples, applied, removes its
// diagnostic.
#[test]
fn us104_suggestions_fix_the_file() {
    let nim = nim();
    let war = war();
    let ex5 = mutate(&nim, 62, "    choose: take, take");
    let cases: Vec<(String, &str)> = vec![
        (
            mutate(&nim, 69, "    require { count(heap(which)) = amount }"),
            "E1012",
        ),
        (ex5, "E2024"),
        (mutate(&war, 72, "      } elif theirs > mine {"), "E1015"),
        (
            nim.trim_end().strip_suffix('}').expect("brace").to_owned(),
            "E1010",
        ),
        (
            mutate(&nim, 7, "  title: \"Nim – wersja Ździsława\";"),
            "E1014",
        ),
        (String::new(), "E1002"),
    ];
    let dir = scratch("fixes");
    for (src, code) in cases {
        put(&dir, "f.rsm", src.as_bytes());
        let r = run_in(&dir, &["check", "--json", "f.rsm"]);
        let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
        let d = v["diagnostics"]
            .as_array()
            .and_then(|ds| ds.iter().find(|d| d["code"] == code))
            .unwrap_or_else(|| panic!("no {code}: {}", r.stdout))
            .clone();
        let fixed = apply(&src, &d["suggestion"]);
        put(&dir, "f.rsm", fixed.as_bytes());
        let r = run_in(&dir, &["check", "--json", "f.rsm"]);
        let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
        let still = v["diagnostics"]
            .as_array()
            .is_some_and(|ds| ds.iter().any(|d| d["code"] == code));
        assert!(!still, "{code} after its fix:\n{}", r.stdout);
    }
    // No suggestion for "did you mean", `E1001` and `W2101`.
    put(
        &dir,
        "f.rsm",
        mutate(&nim, 71, "      move amount from heap(which) to taknen").as_bytes(),
    );
    let r = run_in(&dir, &["check", "--json", "f.rsm"]);
    let v: Value = serde_json::from_str(&r.stdout).expect("JSON");
    for d in v["diagnostics"].as_array().expect("array") {
        assert!(d["suggestion"].is_null(), "{d}");
    }
}

/// Applies a `suggestion` (US-104 brief, section 8) to the text.
fn apply(src: &str, s: &Value) -> String {
    let loc = &s["location"];
    let at = |line: &Value, col: &Value| -> usize {
        let (line, col) = (
            line.as_u64().expect("line") as usize,
            col.as_u64().expect("col") as usize,
        );
        let mut offset = 0;
        for (i, l) in src.split('\n').enumerate() {
            if i + 1 == line {
                return offset + l.chars().take(col - 1).map(char::len_utf8).sum::<usize>();
            }
            offset += l.len() + 1;
        }
        src.len()
    };
    let from = at(&loc["line"], &loc["column"]);
    let to = at(&loc["end_line"], &loc["end_column"]);
    format!(
        "{}{}{}",
        &src[..from],
        s["replacement"].as_str().expect("text"),
        &src[to..]
    )
}

// US-104 N-8: a check of a corpus file is fast.
#[test]
fn us104_check_is_fast() {
    let dir = scratch("fast");
    put(&dir, "war.rsm", war().as_bytes());
    let start = std::time::Instant::now();
    let r = run_in(&dir, &["check", "war.rsm"]);
    assert_eq!(r.code, 0);
    assert!(start.elapsed().as_millis() < 2_000, "{:?}", start.elapsed());
}
