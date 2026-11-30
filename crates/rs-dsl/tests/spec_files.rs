//! US-101: the DSL v0 specification and its two full examples exist and agree
//! on the basics that can be checked before the parser exists (US-102).
//!
//! The files live outside the crate (`docs/`, `games/`), so they are read at
//! run time, not with `include_str!`: the scratch workspaces of the US-002
//! and US-005 tests copy only `crates/`, and `include_str!` would not compile
//! there. Reading files needs `std::fs` and `std::path`, which the N-3 bans of
//! the core `clippy.toml` forbid, so this host-side test allows them locally.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side integration test: reads docs/dsl-spec.md and games/*.rsm from the repository"
)]

use std::fs;
use std::path::PathBuf;

// US-207: the sketch of section 17.2 is an example like Nim and War, but
// not a corpus game (its data are invented, it runs only after US-208).
const EXAMPLE_PATHS: [&str; 3] = [
    "games/nim/nim.rsm",
    "games/war/war.rsm",
    "games/rail-sketch/rail_sketch.rsm",
];

fn read(relative: &str) -> String {
    // crates/rs-dsl -> repository root
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-dsl lives two levels below the repository root")
        .to_path_buf();
    let path = root.join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn examples() -> Vec<(&'static str, String)> {
    EXAMPLE_PATHS.iter().map(|p| (*p, read(p))).collect()
}

// US-101 D-1 D-9: the specification exists before the parser.
#[test]
fn spec_exists_and_covers_the_required_topics() {
    let spec = read("docs/dsl-spec.md");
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
        assert!(
            spec.contains(heading),
            "docs/dsl-spec.md has no section `{heading}`"
        );
    }
}

// US-101: the spec refers to both full examples.
#[test]
fn spec_links_both_examples() {
    let spec = read("docs/dsl-spec.md");
    for path in EXAMPLE_PATHS {
        assert!(
            spec.contains(&format!("../{path}")),
            "docs/dsl-spec.md does not link to {path}"
        );
    }
}

// US-101 D-9: every example file starts with the version header `dsl 0`.
#[test]
fn examples_start_with_the_version_header() {
    for (path, text) in examples() {
        let first = text.lines().next().unwrap_or_default();
        assert_eq!(first, "dsl 0", "{path} must start with `dsl 0`");
    }
}

// US-101 D-5: examples are in canonical form as far as plain text can tell
// (section 3.10 of the spec): LF line ends, two-space indentation without
// tabs, no trailing whitespace, a final newline, lines of at most 100 columns.
#[test]
fn examples_follow_the_canonical_layout() {
    for (path, text) in examples() {
        assert!(!text.contains('\r'), "{path} must use LF line ends");
        assert!(text.ends_with('\n'), "{path} must end with a newline");
        assert!(!text.ends_with("\n\n"), "{path} must end with one newline");
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            assert!(!line.contains('\t'), "{path}:{number} contains a tab");
            assert_eq!(
                line,
                line.trim_end(),
                "{path}:{number} has trailing whitespace"
            );
            let indent = line.len() - line.trim_start().len();
            assert_eq!(indent % 2, 0, "{path}:{number} has odd indentation");
            assert!(
                line.chars().count() <= 100,
                "{path}:{number} is longer than 100 columns"
            );
        }
    }
}

// US-101 T-4: the examples together contain at least one `@assume`, and every
// one of them has the shape `@assume A<n> "<text>"` with ids unique per file.
#[test]
fn examples_use_well_formed_assumptions() {
    let mut total = 0;
    for (path, text) in examples() {
        let mut ids = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| l.starts_with('@')) {
            let rest = line
                .strip_prefix("@assume A")
                .unwrap_or_else(|| panic!("{path}: malformed annotation `{line}`"));
            let (number, quoted) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("{path}: `{line}` has no text"));
            assert!(
                !number.is_empty()
                    && !number.starts_with('0')
                    && number.chars().all(|c| c.is_ascii_digit()),
                "{path}: bad assumption id in `{line}`"
            );
            assert!(
                quoted.len() >= 2 && quoted.starts_with('"') && quoted.ends_with('"'),
                "{path}: assumption text must be one quoted string in `{line}`"
            );
            assert!(!ids.contains(&number), "{path}: duplicate id A{number}");
            ids.push(number);
        }
        total += ids.len();
    }
    assert!(total >= 1, "the examples must contain at least one @assume");
}

// US-207 D-1 D-11: the specification has the sections added for Ticket to
// Ride, and the language version stays `dsl 0` (section 19). The constructs
// themselves are checked by tests/spec/check_spec.py (spec_tools.rs).
#[test]
fn spec_has_the_ticket_to_ride_extensions() {
    let spec = read("docs/dsl-spec.md");
    for heading in [
        "### 7.15 `procedures`",
        "### 8.6 Component patterns and positions (US-207)",
        "### 8.7 Graph functions (US-207)",
        "### 9.8 Moving one component (US-207)",
        "### 9.9 `do`",
        "### 10.10 Turn flow (US-207)",
        "### 13.4 Nodes of the extensions (US-207)",
        "### 17.2 Sketch: a route-building game (US-207)",
        "### 18.1 Added for Ticket to Ride (US-207)",
    ] {
        assert!(
            spec.contains(heading),
            "docs/dsl-spec.md has no section `{heading}`"
        );
    }
    let sketch = spec
        .split("### 17.2 ")
        .nth(1)
        .and_then(|rest| rest.split("```text\n").nth(1))
        .unwrap_or_default();
    let quoted = sketch.split("```").next().unwrap_or_default();
    assert_eq!(
        quoted,
        read("games/rail-sketch/rail_sketch.rsm"),
        "section 17.2 must quote games/rail-sketch/rail_sketch.rsm exactly"
    );
    assert!(
        spec.contains("| 0 | US-207 |"),
        "the change log of section 19 must record US-207 in version 0"
    );
}
