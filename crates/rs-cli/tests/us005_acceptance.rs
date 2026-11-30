//! US-005 acceptance tests (Tester, black box): CLAUDE.md and the PR template.
//!
//! The criteria of US-005 say what CLAUDE.md must describe. A guide for
//! agents is only useful if it is also true, so besides the wording these
//! tests check that:
//!
//! - the fast commands from CLAUDE.md's code blocks run exactly as written
//!   and succeed; the slow ones (the rest of the gate, the local CI run) are
//!   listed in `SLOW_COMMANDS` and run by the gate itself and by
//!   `python3 -I tests/ci/check_workflow.py --run`;
//! - every path, test and helper the guide names exists;
//! - the rules it states hold, by experiment (an integration test of a core
//!   crate that reads a file with `std::fs` fails clippy, `include_str!` and
//!   a local `allow` with a reason pass);
//! - the facts it repeats from other files (gate, exit codes, core crates,
//!   toolchain) agree with those files;
//! - the PR template has the story, requirements and acceptance criteria
//!   fields, outside HTML comments.
//!
//! US-005 (Przekazanie do Claude Code)

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{
    boundaries, cargo, log, metadata, read, reference_members, repo_root, run, scratch_workspace,
};

const CLAUDE_MD: &str = "CLAUDE.md";
const PR_TEMPLATE: &str = ".github/pull_request_template.md";

/// Commands from CLAUDE.md's code blocks that take minutes (a full build or
/// a full test run). They are not run from inside `cargo test`; the gate runs
/// them anyway. Every other command in a code block must be fast and is run
/// by `fast_commands_from_claude_md_run_as_written_and_succeed`.
const SLOW_COMMANDS: [&str; 4] = [
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo test --workspace",
    "cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown",
    "python3 -I tests/ci/check_workflow.py --run",
];

/// Paths CLAUDE.md names that a later story creates. Each one must stay
/// missing until that story, or be removed from this list when it lands.
const PLANNED: [(&str, &str); 2] = [
    ("games/ticket-to-ride/", "US-201"),
    ("games/ticket-to-ride", "US-201"),
];

fn root_file(rel: &str) -> String {
    read(&repo_root().join(rel))
}

/// A fenced code block: the lines between ``` fences, with the fence's
/// indentation removed (CLAUDE.md nests the commit example in a list item).
#[derive(Debug)]
struct Block {
    /// 1-based line of the opening fence.
    line: usize,
    lines: Vec<String>,
}

fn fenced_blocks(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, usize, Vec<String>)> = None;
    for (i, raw) in text.lines().enumerate() {
        let indent = raw.len() - raw.trim_start().len();
        let is_fence = raw.trim_start().starts_with("```");
        match open.take() {
            None if is_fence => open = Some((i + 1, indent, Vec::new())),
            None => {}
            Some((line, _, lines)) if is_fence => blocks.push(Block { line, lines }),
            Some((line, ind, mut lines)) => {
                let content = raw.get(ind.min(indent)..).unwrap_or("").to_owned();
                lines.push(content);
                open = Some((line, ind, lines));
            }
        }
    }
    assert!(open.is_none(), "unclosed code fence");
    blocks
}

/// The text of the `## heading` section (up to the next `## `).
fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("no section `{heading}`"));
    let body = &text[start + heading.len() + 2..];
    let end = body.find("\n## ").unwrap_or(body.len());
    &body[..end]
}

/// The first code block of the `## Bramka jakości` section of a document.
fn gate_block(rel: &str) -> Vec<String> {
    let text = root_file(rel);
    let gate = section(&text, "## Bramka jakości");
    let block = fenced_blocks(gate)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{rel}: `## Bramka jakości` has no code block"));
    block
        .lines
        .into_iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Text with `<!-- ... -->` comments removed: GitHub does not render them,
/// so a field inside a comment is not a field of the PR description.
fn without_html_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => panic!("unclosed HTML comment"),
        }
    }
    out.push_str(rest);
    out
}

/// Every command line in CLAUDE.md's code blocks: lines whose first word
/// is a program (not the commit message example).
fn claude_md_commands() -> Vec<String> {
    fenced_blocks(&root_file(CLAUDE_MD))
        .into_iter()
        .flat_map(|b| b.lines)
        .map(|l| l.trim().to_owned())
        .filter(|l| {
            let first = l.split_whitespace().next().unwrap_or("");
            matches!(
                first,
                "cargo" | "python3" | "python" | "git" | "rustup" | "bash"
            )
        })
        .collect()
}

// --- US-005 criterion 1: what CLAUDE.md describes ---------------------------

// US-005: CLAUDE.md is at the repository root, where Claude Code loads it.
#[test]
fn us005_claude_md_is_at_the_repository_root() {
    let path = repo_root().join(CLAUDE_MD);
    assert!(path.is_file(), "{} is missing", path.display());
    assert!(
        root_file(CLAUDE_MD).trim().len() > 500,
        "CLAUDE.md is (nearly) empty"
    );
}

// US-005: build and test commands. The gate block is the one from
// docs/process.md, word for word, and contains a build and a test command.
#[test]
fn us005_claude_md_gate_block_is_the_gate_from_process_md() {
    let claude = gate_block(CLAUDE_MD);
    let process = gate_block("docs/process.md");
    assert_eq!(
        claude, process,
        "CLAUDE.md gate differs from docs/process.md"
    );
    assert!(claude.iter().any(|c| c.starts_with("cargo build")));
    assert!(claude.iter().any(|c| c.starts_with("cargo test")));
    assert!(claude.iter().any(|c| c.starts_with("cargo clippy")));
    assert!(claude.iter().any(|c| c.starts_with("cargo fmt")));
}

// US-005: the gate and the extra CI command in CLAUDE.md are exactly the
// one-line `run:` steps of ci.yml, in the same order.
#[test]
fn us005_commands_claude_md_attributes_to_ci_are_ci_steps() {
    let ci = root_file(".github/workflows/ci.yml");
    let steps: Vec<String> = ci
        .lines()
        .filter_map(|l| l.trim().strip_prefix("run: "))
        .filter(|r| !r.starts_with('|') && !r.starts_with('>'))
        .map(|r| r.trim().to_owned())
        .collect();
    let gate = gate_block(CLAUDE_MD);
    let positions: Vec<usize> = gate
        .iter()
        .map(|g| {
            steps
                .iter()
                .position(|s| s == g)
                .unwrap_or_else(|| panic!("gate command `{g}` is not a ci.yml step: {steps:?}"))
        })
        .collect();
    assert!(
        positions.windows(2).all(|w| w[0] < w[1]),
        "ci.yml runs the gate in another order than CLAUDE.md: {steps:?}"
    );
    // "CI uruchamia dodatkowo:" and the block after it.
    let text = root_file(CLAUDE_MD);
    let at = text
        .find("CI uruchamia dodatkowo")
        .expect("CLAUDE.md names the extra CI command");
    let extra = fenced_blocks(&text[at..])
        .into_iter()
        .next()
        .expect("a code block follows `CI uruchamia dodatkowo`");
    for cmd in extra
        .lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
    {
        assert!(
            steps.iter().any(|s| s == cmd),
            "CLAUDE.md says CI runs `{cmd}`, ci.yml does not: {steps:?}"
        );
    }
}

// US-005: convention for identifiers in commits: `US-xxx: ...` subject and
// a `Refs:` line, with an example whose identifiers are real.
#[test]
fn us005_claude_md_states_the_commit_convention_with_a_real_example() {
    let text = root_file(CLAUDE_MD);
    assert!(text.contains("`US-xxx: "), "no commit subject convention");
    assert!(text.contains("`Refs:`"), "no `Refs:` convention");
    let example = fenced_blocks(&text)
        .into_iter()
        .find(|b| {
            b.lines
                .first()
                .is_some_and(|l| l.starts_with("US-") && l.contains(": "))
        })
        .expect("CLAUDE.md has a commit message example");
    let subject = &example.lines[0];
    let (story, title) = subject.split_once(": ").expect("`US-xxx: title`");
    assert!(
        story.len() == 6 && story[3..].bytes().all(|b| b.is_ascii_digit()),
        "example subject `{subject}` does not start with US-<3 digits>"
    );
    assert!(
        title.is_ascii(),
        "example subject must be English: `{title}`"
    );
    assert_eq!(
        example.lines.get(1).map(String::as_str),
        Some(""),
        "blank line after the subject"
    );
    let refs = example
        .lines
        .iter()
        .find_map(|l| l.strip_prefix("Refs: "))
        .expect("example has a `Refs: ` line");
    let stories = root_file("docs/user-stories.md");
    assert!(
        stories.contains(&format!("### {story} ")),
        "example story {story} is not in docs/user-stories.md"
    );
    let prd = root_file("PRD.md");
    for id in refs.split(',').map(str::trim) {
        assert!(
            prd.contains(&format!("| {id} |")) || prd.contains(&format!("**{id}**")),
            "example requirement `{id}` is not defined in PRD.md"
        );
    }
}

// US-005: convention for identifiers in tests, with an example comment.
#[test]
fn us005_claude_md_states_the_test_convention() {
    let text = root_file(CLAUDE_MD);
    let line = text
        .lines()
        .find(|l| l.starts_with("- Test:"))
        .expect("CLAUDE.md has a `- Test:` convention");
    assert!(
        line.contains("`// US-"),
        "no `// US-xxx ...` example: {line}"
    );
    assert!(
        line.contains("kryterium akceptacji"),
        "the rule that every criterion has a test is missing: {line}"
    );
}

// US-005: "one milestone, one branch", with branch names that exist in the
// branch table of docs/process.md.
#[test]
fn us005_claude_md_states_one_milestone_one_branch() {
    let text = root_file(CLAUDE_MD);
    assert!(
        text.contains("Jeden kamień milowy to jedna gałąź"),
        "the rule `jeden kamień, jedna gałąź` is missing"
    );
    let process = root_file("docs/process.md");
    let table = section(&process, "## Gałęzie");
    for branch in ["m0-skeleton", "m1-dsl-engine"] {
        assert!(text.contains(&format!("`{branch}`")), "CLAUDE.md: {branch}");
        assert!(
            table.contains(&format!("| `{branch}` |")),
            "CLAUDE.md names {branch}, docs/process.md's branch table does not"
        );
    }
}

// US-005: no changes in reference/ without a human's consent.
#[test]
fn us005_claude_md_forbids_changes_in_reference_without_human_consent() {
    let text = root_file(CLAUDE_MD);
    let line = text
        .lines()
        .find(|l| l.contains("`reference/`") && l.contains("Zakaz"))
        .expect("CLAUDE.md has a ban on changes in `reference/`");
    assert!(
        line.contains("zgody człowieka"),
        "consent is not named: {line}"
    );
    assert!(repo_root().join("reference").is_dir());
}

// US-005 (PRD, Przekazanie do Claude Code): every rule for agents from the
// PRD is in CLAUDE.md.
#[test]
fn us005_claude_md_covers_the_agent_rules_of_the_prd() {
    let text = root_file(CLAUDE_MD);
    for (rule, needle) in [
        (
            "one milestone, one branch",
            "Jeden kamień milowy to jedna gałąź",
        ),
        (
            "separate sessions for reference and engine",
            "Separacja silnika",
        ),
        ("dsl-spec is the only contract", "jedyny kontrakt"),
        ("commit refs requirements", "`Refs:`"),
        ("DSL change: spec, example, test", "Zmiana DSL"),
        ("ban on reference/", "zgody człowieka"),
    ] {
        assert!(text.contains(needle), "CLAUDE.md lacks `{rule}` ({needle})");
    }
}

// --- Commands run as written ------------------------------------------------

/// Runs a CLAUDE.md command line exactly as written, without a shell:
/// whitespace-separated words, plus a trailing `> /dev/null`. Anything else
/// that needs a shell makes the test fail, so a new command gets looked at.
fn run_as_written(line: &str) -> std::process::Output {
    let mut words: Vec<&str> = line.split_whitespace().collect();
    let mut discard_stdout = false;
    if words.ends_with(&[">", "/dev/null"]) {
        words.truncate(words.len() - 2);
        discard_stdout = true;
    }
    for w in &words {
        assert!(
            !w.contains(['|', '&', ';', '>', '<', '$', '`', '*']),
            "`{line}` needs a shell; run it from the script or classify it"
        );
    }
    let (program, args) = words.split_first().expect("empty command");
    let mut cmd = if *program == "cargo" {
        cargo()
    } else {
        Command::new(program)
    };
    cmd.current_dir(repo_root()).args(args);
    if discard_stdout {
        cmd.stdout(Stdio::null());
    }
    cmd.output()
        .unwrap_or_else(|e| panic!("cannot start `{line}`: {e}"))
}

fn python_with_yaml() -> bool {
    Command::new("python3")
        .args(["-I", "-c", "import yaml"])
        .output()
        .is_ok_and(|o| o.status.success())
}

// US-005: every fast command from a code block in CLAUDE.md, run exactly as
// written from the repository root, succeeds. The slow ones are listed in
// SLOW_COMMANDS; a new command must be added to one of the two groups.
#[test]
fn us005_fast_commands_from_claude_md_run_as_written_and_succeed() {
    let commands = claude_md_commands();
    assert!(
        commands.len() >= 6,
        "expected the gate, the lock check and the local CI run: {commands:?}"
    );
    for slow in SLOW_COMMANDS {
        assert!(
            commands.iter().any(|c| c == slow),
            "SLOW_COMMANDS lists `{slow}`, CLAUDE.md no longer does"
        );
    }
    let mut ran = Vec::new();
    for line in commands
        .iter()
        .filter(|c| !SLOW_COMMANDS.contains(&c.as_str()))
    {
        let out = run_as_written(line);
        assert!(
            out.status.success(),
            "`{line}` from CLAUDE.md fails\n{}",
            log(&out)
        );
        ran.push(line.clone());
    }
    assert!(
        ran.iter().any(|c| c.starts_with("cargo fmt")),
        "the gate's fmt step was not run: {ran:?}"
    );
    assert!(
        ran.iter().any(|c| c.starts_with("cargo metadata --locked")),
        "the lock check was not run: {ran:?}"
    );
}

// US-005: commands CLAUDE.md gives inline, outside code blocks: the
// structure-only CI check, `cargo tree` for the allow-list, and the single
// test file command (`--no-run`, so that it only proves the target exists;
// running it would rebuild and rerun nested cargo).
#[test]
fn us005_inline_commands_from_claude_md_work() {
    let text = root_file(CLAUDE_MD);
    for inline in [
        "`cargo tree -p rs-engine -e normal,build`",
        "`cargo test -p rs-cli --test us002_acceptance`",
        "Bez `--run` sprawdza tylko strukturę workflow",
    ] {
        assert!(text.contains(inline), "CLAUDE.md no longer says {inline}");
    }
    let out = run_as_written("cargo tree -p rs-engine -e normal,build");
    assert!(out.status.success(), "cargo tree fails\n{}", log(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("rs-engine "),
        "cargo tree prints the tree of rs-engine\n{}",
        log(&out)
    );
    let tests_dir = repo_root().join("crates/rs-cli/tests");
    assert!(tests_dir.join("us002_acceptance.rs").is_file());
    if python_with_yaml() {
        let out = run_as_written("python3 -I tests/ci/check_workflow.py");
        assert!(
            out.status.success(),
            "`python3 -I tests/ci/check_workflow.py` fails\n{}",
            log(&out)
        );
    } else {
        eprintln!("US-005: python3 with PyYAML not found, check_workflow.py not run");
    }
}

// --- Everything CLAUDE.md names exists --------------------------------------

/// Path-like words in CLAUDE.md: Markdown link targets and words in `code`
/// spans that contain a `/` or end with a file extension.
fn named_paths(text: &str) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    let mut rest = text;
    while let Some(i) = rest.find("](") {
        rest = &rest[i + 2..];
        let end = rest.find(')').unwrap_or(rest.len());
        let target = rest[..end].split('#').next().unwrap_or("");
        if !target.is_empty() && !target.contains("://") {
            paths.insert(target.to_owned());
        }
    }
    for (i, span) in text.split('`').enumerate() {
        if i % 2 == 0 || span.contains('\n') {
            continue;
        }
        for word in span.split_whitespace() {
            let ext = [".md", ".rs", ".toml", ".py", ".yml", ".json", ".rsm"];
            let has_ext = ext
                .iter()
                .any(|e| word.ends_with(e) && word.len() > e.len());
            if (word.contains('/') && word != "//" && word != "/dev/null") || has_ext {
                paths.insert(word.to_owned());
            }
        }
    }
    paths
}

/// Where a named path is: as given from the root, a bare file name of one of
/// the directories CLAUDE.md talks about, or `{a,b}` expanded.
fn resolve(name: &str) -> Vec<PathBuf> {
    let root = repo_root();
    if let (Some(open), Some(close)) = (name.find('{'), name.find('}')) {
        return name[open + 1..close]
            .split(',')
            .map(|alt| root.join(format!("{}{alt}{}", &name[..open], &name[close + 1..])))
            .collect();
    }
    if name.contains('/') {
        return vec![root.join(name)];
    }
    let dirs = [
        "",
        "crates/rs-cli/tests",
        ".github/workflows",
        "crates/rs-dsl",
        "crates/rs-dsl/src",
    ];
    let found: Vec<PathBuf> = dirs
        .iter()
        .map(|d| root.join(d).join(name))
        .filter(|p| p.exists())
        .take(1)
        .collect();
    if found.is_empty() {
        vec![root.join(name)]
    } else {
        found
    }
}

// US-005: every file and directory CLAUDE.md names exists, except
// placeholders (`<...>`) and the paths in PLANNED, which must still be
// missing (so that PLANNED does not hide a typo for a real path).
#[test]
fn us005_every_path_named_in_claude_md_exists() {
    let text = root_file(CLAUDE_MD);
    let paths = named_paths(&text);
    assert!(paths.len() > 20, "found too few paths: {paths:?}");
    let mut missing = Vec::new();
    for name in &paths {
        if name.contains('<') {
            continue;
        }
        let planned = PLANNED
            .iter()
            .any(|(p, _)| p == name || p.trim_end_matches('/') == name);
        for path in resolve(name) {
            if !path.exists() && !planned {
                missing.push(name.clone());
            }
        }
    }
    // `nim/`, `war/`, `ticket-to-ride/` are named relative to `games/`.
    for sub in ["nim/", "war/", "ticket-to-ride/"] {
        if paths.contains(sub) {
            missing.retain(|m| m != sub);
            assert!(text.contains("`games/` | korpus"));
        }
    }
    assert!(
        missing.is_empty(),
        "CLAUDE.md names missing paths: {missing:?}"
    );
    for (path, story) in PLANNED {
        assert!(
            !repo_root().join(path).exists(),
            "{path} exists now ({story}): remove it from PLANNED"
        );
    }
}

// US-005: tests and helpers CLAUDE.md names by name exist.
#[test]
fn us005_tests_and_helpers_named_in_claude_md_exist() {
    let text = root_file(CLAUDE_MD);
    let tests_dir = repo_root().join("crates/rs-cli/tests");
    let all_tests: String = fs::read_dir(&tests_dir)
        .expect("read crates/rs-cli/tests")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .map(|e| read(&e.path()))
        .collect();
    let test_fn = "workspace_rust_version_matches_the_pinned_toolchain";
    assert!(text.contains(test_fn));
    assert!(
        all_tests.contains(&format!("fn {test_fn}()")),
        "CLAUDE.md names test `{test_fn}`, no test has that name"
    );
    let helpers = read(&tests_dir.join("common/mod.rs"));
    for helper in [
        "repo_root",
        "cargo",
        "metadata",
        "boundaries",
        "scratch_workspace",
    ] {
        assert!(text.contains(&format!("`{helper}`")), "CLAUDE.md: {helper}");
        assert!(
            helpers.contains(&format!("pub fn {helper}(")),
            "CLAUDE.md names helper `{helper}`, common/mod.rs has no such pub fn"
        );
    }
    // What CLAUDE.md says `common::cargo()` clears.
    for var in ["CARGO_TARGET_DIR", "RUSTFLAGS"] {
        assert!(text.contains(&format!("`{var}`")));
        assert!(
            helpers.contains(&format!(".env_remove(\"{var}\")")),
            "CLAUDE.md says common::cargo() clears {var}, it does not"
        );
    }
    // What CLAUDE.md says `scratch_workspace` copies.
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        assert!(
            helpers.contains(&format!("\"{f}\"")),
            "scratch_workspace: {f}"
        );
    }
}

// US-005: the structure table lists every crate of the workspace, and
// nothing that is not one.
#[test]
fn us005_structure_table_lists_exactly_the_workspace_crates() {
    let text = root_file(CLAUDE_MD);
    let table = section(&text, "## Struktura repo");
    let listed: BTreeSet<String> = table
        .lines()
        .filter_map(|l| l.strip_prefix("| `crates/"))
        .filter_map(|l| l.split('`').next())
        .map(str::to_owned)
        .collect();
    let members: BTreeSet<String> = metadata()["workspace_members"]
        .as_array()
        .expect("workspace_members")
        .iter()
        .filter_map(|id| {
            metadata()["packages"]
                .as_array()?
                .iter()
                .find(|p| p["id"] == *id)
                .and_then(|p| p["name"].as_str())
                .map(str::to_owned)
        })
        .collect();
    // Reference implementations (US-202) are listed as `reference/`.
    let reference = reference_members();
    let members: BTreeSet<String> = members.difference(&reference).cloned().collect();
    assert!(table.contains("| `reference/` |"), "CLAUDE.md: reference/");
    assert_eq!(listed, members, "CLAUDE.md structure table vs workspace");
}

// US-005: the core crates, their layer order and the metadata keys CLAUDE.md
// describes are those of [workspace.metadata.rulesmith], and the WASM gate
// command builds exactly the core.
#[test]
fn us005_core_crates_in_claude_md_match_cargo_metadata() {
    let text = root_file(CLAUDE_MD);
    let b = boundaries();
    let layers = b
        .core
        .iter()
        .map(|c| format!("`{c}`"))
        .collect::<Vec<_>>()
        .join(" < ");
    assert!(
        text.contains(&layers),
        "CLAUDE.md does not give the core layers as `{layers}`"
    );
    let wasm = gate_block(CLAUDE_MD)
        .into_iter()
        .find(|c| c.contains("wasm32-unknown-unknown"))
        .expect("gate builds for wasm32");
    let words: Vec<&str> = wasm.split_whitespace().collect();
    let built: Vec<&str> = words
        .windows(2)
        .filter(|w| w[0] == "-p")
        .map(|w| w[1])
        .collect();
    assert_eq!(built, b.core, "WASM gate command vs core crates");
    for key in [
        "core",
        "non-core",
        "forbidden-for-core",
        "core-allowed-external",
    ] {
        assert!(text.contains(&format!("`{key}`")), "CLAUDE.md: `{key}`");
        let manifest = root_file("Cargo.toml");
        assert!(
            manifest.contains(&format!("\n{key} =")) || manifest.contains(&format!(".{key}]")),
            "Cargo.toml has no `{key}`"
        );
    }
    let mut every = b.core.clone();
    every.extend(b.non_core.iter().cloned());
    for f in &b.forbidden_for_core {
        assert!(text.contains(&format!("`{f}`")), "CLAUDE.md: forbidden {f}");
    }
    // The nine crates of the PRD, plus the reference implementations
    // (US-202), which are non-core.
    let reference = reference_members();
    every.retain(|c| !reference.contains(c));
    assert_eq!(every.len(), 9);
}

// US-005: "Każdy crate dziedziczy rust-version.workspace = true i
// [lints] workspace = true", and the toolchain facts.
#[test]
fn us005_toolchain_and_inheritance_facts_in_claude_md_hold() {
    for b in fs::read_dir(repo_root().join("crates")).expect("crates/") {
        let dir = b.expect("entry").path();
        let manifest = read(&dir.join("Cargo.toml"));
        assert!(
            manifest.contains("rust-version.workspace = true"),
            "{}: no rust-version.workspace = true",
            dir.display()
        );
        assert!(
            manifest.contains("[lints]\nworkspace = true"),
            "{}: no [lints] workspace = true",
            dir.display()
        );
    }
    let toolchain = root_file("rust-toolchain.toml");
    for needle in ["\"rustfmt\"", "\"clippy\"", "\"wasm32-unknown-unknown\""] {
        assert!(toolchain.contains(needle), "rust-toolchain.toml: {needle}");
    }
    let channel = toolchain
        .lines()
        .find_map(|l| l.strip_prefix("channel = "))
        .expect("channel");
    let manifest = root_file("Cargo.toml");
    assert!(
        manifest.contains(&format!("rust-version = {channel}")),
        "channel {channel} vs workspace rust-version"
    );
}

// US-005: the exit codes CLAUDE.md repeats are the table of the CLI brief.
#[test]
fn us005_exit_codes_in_claude_md_match_the_cli_brief() {
    let text = root_file(CLAUDE_MD);
    let start = text
        .find("kody wyjścia ")
        .expect("CLAUDE.md lists exit codes")
        + 13;
    let end = start + text[start..].find(';').expect("`;` after the codes");
    let claude: BTreeSet<(u32, String)> = text[start..end]
        .split(", ")
        .map(|item| {
            let (code, name) = item.trim().split_once(' ').expect("`N `name``");
            (
                code.parse().expect("numeric exit code"),
                name.trim_matches('`').to_owned(),
            )
        })
        .collect();
    let brief = root_file("docs/ux/US-004.md");
    let table: BTreeSet<(u32, String)> = brief
        .lines()
        .filter_map(|l| {
            let mut cells = l.split('|').map(str::trim).skip(1);
            let code = cells.next()?.parse().ok()?;
            let name = cells.next()?.strip_prefix('`')?.strip_suffix('`')?;
            Some((code, name.to_owned()))
        })
        .collect();
    assert_eq!(claude, table, "CLAUDE.md exit codes vs docs/ux/US-004.md");
}

// US-005: "Końce linii LF wszędzie: wymusza je .gitattributes".
#[test]
fn us005_lf_rule_is_enforced_by_gitattributes() {
    assert!(
        root_file(".gitattributes")
            .lines()
            .any(|l| l.trim() == "* text=auto eol=lf")
    );
    let out = Command::new("git")
        .current_dir(repo_root())
        .args([
            "check-attr",
            "eol",
            "--",
            "CLAUDE.md",
            PR_TEMPLATE,
            "Cargo.toml",
        ])
        .output();
    let Ok(out) = out else {
        eprintln!("US-005: git not found, check-attr skipped");
        return;
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.lines().filter(|l| l.ends_with(": eol: lf")).count(),
        3,
        "git check-attr eol\n{stdout}"
    );
    for f in [CLAUDE_MD, PR_TEMPLATE] {
        let bytes = fs::read(repo_root().join(f)).expect("read");
        assert!(!bytes.contains(&b'\r'), "{f} has CRLF");
    }
}

// --- The rules work: integration tests of core crates -----------------------

fn scratch_target() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("us005-tester-target")
}

fn write(path: &Path, code: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, code).expect("write probe");
}

fn clippy_all_targets(scratch: &Path, name: &str) -> std::process::Output {
    // `--keep-going`: a failing test target must not stop Cargo from
    // checking the others, or which probes are reported depends on the
    // order Cargo schedules the crate's test targets in.
    run(cargo()
        .current_dir(scratch)
        .args([
            "clippy",
            "--offline",
            "--keep-going",
            "-p",
            name,
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ])
        .env("CARGO_TARGET_DIR", scratch_target()))
}

const FS_PROBE: &str = r#"// US-005 probe: reads a fixture with std::fs.
#[test]
fn us005_reads_fixture_with_std_fs() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    assert!(text.is_ok());
}
"#;

const PRINTLN_PROBE: &str = r#"// US-005 probe: prints from a test.
#[test]
fn us005_prints() {
    println!("hello");
}
"#;

const INCLUDE_STR_PROBE: &str = r#"// US-005 probe: reads a fixture with include_str!.
const MANIFEST: &str = include_str!("../Cargo.toml");

#[test]
fn us005_reads_fixture_with_include_str() {
    assert!(MANIFEST.contains("[package]"));
}
"#;

const LOCAL_ALLOW_PROBE: &str = r#"// US-005 probe: std::fs with a local allow and a reason.
#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "US-005 probe: the fixture is read at run time"
)]
fn us005_reads_fixture_with_local_allow() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    assert!(text.is_ok());
}
"#;

const UNIT_TEST_ALLOW_PROBE: &str = r#"
// US-005 probe: the `forbid` of N-3 is outside cfg(test), so a unit test
// may allow a banned call locally.
#[cfg(test)]
mod us005_unit_probe {
    #[test]
    #[allow(clippy::disallowed_methods, reason = "US-005 probe: unit test fixture")]
    fn reads_fixture() {
        assert!(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).is_ok());
    }
}
"#;

// US-005 N-3: what CLAUDE.md says about integration tests of core crates
// holds in each core crate: `std::fs` (and `println!`) in `tests/` fails
// `cargo clippy --all-targets -- -D warnings` because clippy.toml applies.
#[test]
fn us005_core_integration_test_with_std_fs_fails_clippy() {
    let core = boundaries().core;
    let scratch = scratch_workspace("us005-tester-bad", &core);
    for name in &core {
        let tests = scratch.join("crates").join(name).join("tests");
        write(&tests.join("us005_fs_probe.rs"), FS_PROBE);
        write(&tests.join("us005_println_probe.rs"), PRINTLN_PROBE);
    }
    for name in &core {
        let out = clippy_all_targets(&scratch, name);
        let text = log(&out);
        assert!(
            !out.status.success(),
            "{name}: clippy accepted std::fs in tests/\n{text}"
        );
        for needle in [
            "use of a disallowed method `std::fs::read_to_string`",
            "us005_fs_probe.rs",
            "use of a disallowed macro `std::println`",
            "us005_println_probe.rs",
        ] {
            assert!(text.contains(needle), "{name}: expected `{needle}`\n{text}");
        }
    }
}

// US-005 N-3: the two ways CLAUDE.md gives to read fixtures in a core
// crate's tests pass clippy: `include_str!` and a local
// `#[allow(clippy::disallowed_methods, reason = "...")]`; so does a local
// allow in a unit test (`forbid` is only outside cfg(test)).
#[test]
fn us005_core_integration_test_with_include_str_or_local_allow_passes_clippy() {
    let core = boundaries().core;
    let scratch = scratch_workspace("us005-tester-good", &core);
    for name in &core {
        let krate = scratch.join("crates").join(name);
        write(&krate.join("tests/us005_include_str.rs"), INCLUDE_STR_PROBE);
        write(&krate.join("tests/us005_local_allow.rs"), LOCAL_ALLOW_PROBE);
        let lib = krate.join("src/lib.rs");
        let mut code = read(&lib);
        code.push_str(UNIT_TEST_ALLOW_PROBE);
        fs::write(&lib, code).expect("write lib.rs");
    }
    for name in &core {
        let out = clippy_all_targets(&scratch, name);
        assert!(
            out.status.success(),
            "{name}: the fixture patterns from CLAUDE.md fail clippy\n{}",
            log(&out)
        );
    }
}

// --- US-005 criterion 2: the PR template ------------------------------------

// US-005: the PR template is where GitHub picks it up and has the fields
// story, requirements and acceptance criteria, visible (not in a comment).
#[test]
fn us005_pr_template_has_story_requirements_and_acceptance_criteria() {
    let path = repo_root().join(PR_TEMPLATE);
    assert!(path.is_file(), "{} is missing", path.display());
    let visible = without_html_comments(&read(&path));
    let headings: Vec<&str> = visible.lines().filter(|l| l.starts_with("## ")).collect();
    for field in ["## Story", "## Wymagania", "## Kryteria akceptacji"] {
        assert!(
            headings.contains(&field),
            "PR template has no visible `{field}`: {headings:?}"
        );
    }
    let order: Vec<usize> = ["## Story", "## Wymagania", "## Kryteria akceptacji"]
        .iter()
        .map(|f| headings.iter().position(|h| h == f).expect("heading"))
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "fields out of order");
    let requirements = section(&visible, "## Wymagania");
    assert!(
        requirements.contains("Refs:"),
        "the requirements field uses the `Refs:` convention"
    );
    let criteria = section(&visible, "## Kryteria akceptacji");
    let header = criteria
        .lines()
        .find(|l| l.starts_with('|'))
        .expect("acceptance criteria table");
    for col in ["Kryterium", "Test"] {
        assert!(header.contains(col), "criteria table has no `{col}` column");
    }
}

// US-005: the gate in the PR template is the gate of CLAUDE.md.
#[test]
fn us005_pr_template_gate_matches_claude_md() {
    assert_eq!(gate_block(PR_TEMPLATE), gate_block(CLAUDE_MD));
}

// Self-check of the parsers used above.
#[test]
fn us005_parsers_handle_indented_fences_and_comments() {
    let md = "a\n```\nx\n```\n- item\n\n  ```\n  US-1: y\n\n  Refs: N-1\n  ```\n";
    let blocks = fenced_blocks(md);
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].lines, ["x"]);
    assert_eq!(blocks[1].lines, ["US-1: y", "", "Refs: N-1"]);
    assert_eq!(blocks[1].line, 7);
    assert_eq!(without_html_comments("a<!-- b\n## X -->c"), "ac");
    let p = named_paths("see [x](docs/a.md#b) and `crates/x/` and `lib.rs` and `a b`");
    assert_eq!(
        p,
        ["crates/x/", "docs/a.md", "lib.rs"]
            .into_iter()
            .map(String::from)
            .collect()
    );
}
