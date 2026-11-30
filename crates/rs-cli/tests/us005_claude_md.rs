//! US-005: CLAUDE.md and the pull request template.
//!
//! The documents are prose, so these tests check only what must not drift:
//! that both files exist, that the PR template has the required fields, that
//! the gate commands in both are exactly the gate of docs/process.md (which
//! US-003 ties to CI), that the extra CI commands CLAUDE.md quotes are the
//! ones CI runs, and that CLAUDE.md still states the rules the story asks
//! for and points at files that exist.
//!
//! US-005 N-7

mod common;

use std::path::Path;

use common::{boundaries, read, reference_members, repo_root};

const CLAUDE_MD: &str = "CLAUDE.md";
const PR_TEMPLATE: &str = ".github/pull_request_template.md";
const PROCESS_MD: &str = "docs/process.md";
const WORKFLOW: &str = ".github/workflows/ci.yml";
const GATE_HEADING: &str = "## Bramka jakości";

fn read_rel(rel: &str) -> String {
    read(&repo_root().join(rel))
}

/// Non-empty lines of the first fenced code block under the single
/// `## Bramka jakości` heading of a Markdown document.
fn gate_block(doc: &str) -> Result<Vec<String>, String> {
    let lines: Vec<&str> = doc.lines().collect();
    let headings: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim_end() == GATE_HEADING)
        .map(|(i, _)| i)
        .collect();
    let [start] = headings.as_slice() else {
        return Err(format!(
            "expected exactly one `{GATE_HEADING}` heading, found {}",
            headings.len()
        ));
    };
    let mut rest = lines.iter().skip(start + 1);
    for line in rest.by_ref() {
        if line.starts_with("```") {
            break;
        }
        if line.starts_with("## ") {
            return Err(format!("no code block before the next heading `{line}`"));
        }
    }
    let mut commands = Vec::new();
    for line in rest {
        if line.starts_with("```") {
            return Ok(commands);
        }
        if !line.trim().is_empty() {
            commands.push(line.trim().to_owned());
        }
    }
    Err("the gate code block is not closed".to_owned())
}

fn process_gate() -> Vec<String> {
    let gate = gate_block(&read_rel(PROCESS_MD)).expect("docs/process.md gate block");
    assert_eq!(
        gate.len(),
        4,
        "docs/process.md gate has 4 commands: {gate:?}"
    );
    gate
}

/// Level-2 headings (`## ...`) of a Markdown document.
fn headings(doc: &str) -> Vec<&str> {
    doc.lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(str::trim)
        .collect()
}

// US-005: CLAUDE.md is at the repository root, where Claude Code loads it.
#[test]
fn us005_claude_md_exists_at_the_repository_root() {
    let path = repo_root().join(CLAUDE_MD);
    assert!(path.is_file(), "{CLAUDE_MD} is missing");
    let bytes = std::fs::read(&path).expect("read CLAUDE.md");
    assert!(bytes.len() > 1000, "{CLAUDE_MD} is almost empty");
    assert!(!bytes.contains(&b'\r'), "{CLAUDE_MD} has CRLF line endings");
}

// US-005: the build and test commands in CLAUDE.md are the gate of
// docs/process.md, verbatim and in the same order.
#[test]
fn us005_claude_md_gate_is_identical_to_process_md() {
    let claude = gate_block(&read_rel(CLAUDE_MD)).expect("CLAUDE.md gate block");
    assert_eq!(
        claude,
        process_gate(),
        "the gate in {CLAUDE_MD} differs from {PROCESS_MD}: change both (and ci.yml) together"
    );
}

// US-005: the PR template quotes the same gate.
#[test]
fn us005_pr_template_gate_is_identical_to_process_md() {
    let template = gate_block(&read_rel(PR_TEMPLATE)).expect("PR template gate block");
    assert_eq!(
        template,
        process_gate(),
        "the gate in {PR_TEMPLATE} differs from {PROCESS_MD}"
    );
}

// US-005: the PR template has the fields story, requirements and acceptance
// criteria, plus the gate and deviations.
#[test]
fn us005_pr_template_has_the_required_fields() {
    let path = repo_root().join(PR_TEMPLATE);
    assert!(path.is_file(), "{PR_TEMPLATE} is missing");
    let text = read(&path);
    assert!(!text.contains('\r'), "{PR_TEMPLATE} has CRLF line endings");
    let found = headings(&text);
    for field in [
        "Story",
        "Wymagania",
        "Kryteria akceptacji",
        "Bramka jakości",
        "Odstępstwa",
    ] {
        let n = found.iter().filter(|h| **h == field).count();
        assert_eq!(
            n, 1,
            "{PR_TEMPLATE} needs exactly one `## {field}` section, found {n}"
        );
    }
    assert!(
        text.lines().any(|l| l.starts_with("Refs:")),
        "{PR_TEMPLATE} asks for requirement ids in a `Refs:` line"
    );
}

// US-005: CLAUDE.md describes the identifier convention for commits
// (`US-xxx: ...` and `Refs:`) and for tests (`// US-...`).
#[test]
fn us005_claude_md_describes_identifiers_in_commits_and_tests() {
    let text = read_rel(CLAUDE_MD);
    for needle in ["`US-xxx: ", "Refs:", "// US-"] {
        assert!(
            text.contains(needle),
            "{CLAUDE_MD} must describe the identifier convention (missing `{needle}`)"
        );
    }
}

// US-005: CLAUDE.md states "one milestone, one branch".
#[test]
fn us005_claude_md_states_one_milestone_one_branch() {
    let text = read_rel(CLAUDE_MD);
    assert!(
        text.contains("Jeden kamień milowy to jedna gałąź"),
        "{CLAUDE_MD} must state the rule `one milestone, one branch`"
    );
}

// US-005: CLAUDE.md forbids changes in reference/ without human approval.
#[test]
fn us005_claude_md_forbids_changes_in_reference_without_human_approval() {
    let text = read_rel(CLAUDE_MD);
    assert!(
        text.lines()
            .any(|l| l.contains("`reference/`") && l.contains("bez zgody człowieka")),
        "{CLAUDE_MD} must forbid changes in `reference/` without human approval"
    );
}

// US-005 N-7: the commands CLAUDE.md quotes next to the gate are the ones CI
// and its local check really run.
#[test]
fn us005_claude_md_extra_commands_match_ci() {
    let claude = read_rel(CLAUDE_MD);
    let claude_lines: Vec<&str> = claude.lines().map(str::trim).collect();
    let workflow = read_rel(WORKFLOW);
    let lock_check = workflow
        .lines()
        .filter_map(|l| l.trim().strip_prefix("run: "))
        .find(|cmd| cmd.starts_with("cargo metadata --locked"))
        .expect("ci.yml has a one-line `cargo metadata --locked` step");
    assert!(
        claude_lines.contains(&lock_check),
        "{CLAUDE_MD} must quote the Cargo.lock check exactly as ci.yml runs it: `{lock_check}`"
    );
    assert!(
        read_rel(PR_TEMPLATE).contains(lock_check),
        "{PR_TEMPLATE} must quote the Cargo.lock check exactly as ci.yml runs it"
    );

    let local_ci = "python3 -I tests/ci/check_workflow.py --run";
    assert!(
        claude_lines.contains(&local_ci),
        "{CLAUDE_MD} must give the local CI check `{local_ci}`"
    );
    assert!(
        repo_root().join("tests/ci/check_workflow.py").is_file(),
        "tests/ci/check_workflow.py is missing"
    );
}

/// Targets of inline Markdown links `[text](target)`.
fn link_targets(doc: &str) -> Vec<&str> {
    doc.split("](")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(target, _)| target))
        .collect()
}

// US-005: every relative link in CLAUDE.md points at a file or directory
// that exists, so the guide does not send agents to stale paths.
#[test]
fn us005_claude_md_links_resolve() {
    let text = read_rel(CLAUDE_MD);
    let targets = link_targets(&text);
    assert!(
        targets.len() >= 5,
        "{CLAUDE_MD} links its sources: {targets:?}"
    );
    let root = repo_root();
    for target in targets {
        if target.starts_with("http://") || target.starts_with("https://") {
            continue;
        }
        let path = target.split('#').next().unwrap_or(target);
        if path.is_empty() {
            continue;
        }
        assert!(
            root.join(Path::new(path)).exists(),
            "{CLAUDE_MD} links to `{target}`, which does not exist"
        );
    }
}

#[test]
fn us005_link_targets_parses_inline_links() {
    let doc = "See [PRD](PRD.md), [a](docs/x.md#y) and [web](https://e.org).";
    assert_eq!(
        link_targets(doc),
        ["PRD.md", "docs/x.md#y", "https://e.org"]
    );
}

// US-005 N-4: CLAUDE.md names every workspace member and the core layers in
// the order of `core` in [workspace.metadata.rulesmith].
#[test]
fn us005_claude_md_matches_the_workspace_layout() {
    let text = read_rel(CLAUDE_MD);
    let b = boundaries();
    // Reference implementations (US-202) are described by the `reference/`
    // row, not as crates/ members.
    let reference = reference_members();
    assert!(
        reference.is_empty() || text.contains("`reference/`"),
        "{CLAUDE_MD} does not describe reference/"
    );
    for name in b
        .core
        .iter()
        .chain(&b.non_core)
        .filter(|n| !reference.contains(*n))
    {
        assert!(
            text.contains(&format!("`crates/{name}`")),
            "{CLAUDE_MD} does not describe workspace member `crates/{name}`"
        );
    }
    let layers = b
        .core
        .iter()
        .map(|c| format!("`{c}`"))
        .collect::<Vec<_>>()
        .join(" < ");
    assert!(
        text.contains(&layers),
        "{CLAUDE_MD} must give the core layers as `{layers}`"
    );
}

// US-005: the extractor finds the block and rejects ambiguous documents, so
// the comparisons above cannot pass on an empty or wrong block.
#[test]
fn us005_gate_block_extraction() {
    let ok = "# T\n\n## Bramka jakości\n\nText.\n\n```\na\n\n b \n```\n\n## Next\n";
    assert_eq!(gate_block(ok), Ok(vec!["a".to_owned(), "b".to_owned()]));
    assert!(gate_block("# T\n```\na\n```\n").is_err(), "no heading");
    assert!(
        gate_block("## Bramka jakości\n```\na\n```\n## Bramka jakości\n```\nb\n```\n").is_err(),
        "two headings"
    );
    assert!(
        gate_block("## Bramka jakości\ntext\n## Other\n```\na\n```\n").is_err(),
        "block under another heading"
    );
    assert!(
        gate_block("## Bramka jakości\n```\na\n").is_err(),
        "unclosed"
    );
}
