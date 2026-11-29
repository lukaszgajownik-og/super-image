//! US-101: the DSL v0 specification and its two full examples exist and agree
//! on the basics that can be checked before the parser exists (US-102).
//!
//! Plain file-system checks, no dependencies, run on every platform.

use std::fs;
use std::path::{Path, PathBuf};

const SPEC: &str = "docs/dsl-spec.md";
const EXAMPLES: [&str; 2] = ["games/nim/nim.rsm", "games/war/war.rsm"];

fn repo_root() -> PathBuf {
    // crates/rs-dsl -> repository root
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-dsl lives two levels below the repository root")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

// US-101 D-1 D-9: the specification exists before the parser.
#[test]
fn spec_exists_and_covers_the_required_topics() {
    let spec = read(SPEC);
    for heading in [
        "## 2. Syntax at a glance",
        "## 4. Grammar",
        "### 3.2 Version header (D-9)",
        "## 7. Game model, section by section",
        "### 8.2 Integer arithmetic (D-4)",
        "### 10.8 Totality and the step budget (D-3)",
        "## 11. Randomness",
        "## 12. Actions, observations and outcomes as data",
        "## 13. Canonical AST in JSON",
        "## 14. Static validation",
        "## 15. Diagnostic codes",
        "### 7.2 `params` (D-8)",
        "### 7.13 `invariants` (D-10)",
        "### 7.14 `goals` (D-10)",
        "### 3.5 Annotations (T-4)",
        "## 18. Beyond v0",
    ] {
        assert!(spec.contains(heading), "{SPEC} has no section `{heading}`");
    }
}

// US-101: the spec refers to both full examples.
#[test]
fn spec_links_both_examples() {
    let spec = read(SPEC);
    for example in EXAMPLES {
        assert!(
            spec.contains(&format!("../{example}")),
            "{SPEC} does not link to {example}"
        );
    }
}

// US-101 D-9: every example file starts with the version header `dsl 0`.
#[test]
fn examples_start_with_the_version_header() {
    for example in EXAMPLES {
        let text = read(example);
        let first = text.lines().next().unwrap_or_default();
        assert_eq!(first, "dsl 0", "{example} must start with `dsl 0`");
    }
}

// US-101 D-5: examples are in canonical form as far as plain text can tell
// (section 3.10 of the spec): LF line ends, two-space indentation without
// tabs, no trailing whitespace, a final newline, lines of at most 100 columns.
#[test]
fn examples_follow_the_canonical_layout() {
    for example in EXAMPLES {
        let text = read(example);
        assert!(!text.contains('\r'), "{example} must use LF line ends");
        assert!(text.ends_with('\n'), "{example} must end with a newline");
        assert!(
            !text.ends_with("\n\n"),
            "{example} must end with one newline"
        );
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            assert!(!line.contains('\t'), "{example}:{number} contains a tab");
            assert_eq!(
                line,
                line.trim_end(),
                "{example}:{number} has trailing whitespace"
            );
            let indent = line.len() - line.trim_start().len();
            assert_eq!(indent % 2, 0, "{example}:{number} has odd indentation");
            assert!(
                line.chars().count() <= 100,
                "{example}:{number} is longer than 100 columns"
            );
        }
    }
}

// US-101 T-4: the examples together contain at least one `@assume`, and every
// one of them has the shape `@assume A<n> "<text>"` with ids unique per file.
#[test]
fn examples_use_well_formed_assumptions() {
    let mut total = 0;
    for example in EXAMPLES {
        let text = read(example);
        let mut ids = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| l.starts_with('@')) {
            let rest = line
                .strip_prefix("@assume A")
                .unwrap_or_else(|| panic!("{example}: malformed annotation `{line}`"));
            let (number, quoted) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("{example}: `{line}` has no text"));
            assert!(
                !number.is_empty()
                    && !number.starts_with('0')
                    && number.chars().all(|c| c.is_ascii_digit()),
                "{example}: bad assumption id in `{line}`"
            );
            assert!(
                quoted.len() >= 2 && quoted.starts_with('"') && quoted.ends_with('"'),
                "{example}: assumption text must be one quoted string in `{line}`"
            );
            assert!(!ids.contains(&number), "{example}: duplicate id A{number}");
            ids.push(number);
        }
        total += ids.len();
    }
    assert!(total >= 1, "the examples must contain at least one @assume");
}
