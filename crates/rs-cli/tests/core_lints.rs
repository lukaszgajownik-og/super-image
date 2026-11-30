//! US-002: the lint configuration of every core crate.
//!
//! The core lints are crate attributes in each core crate's lib.rs (Cargo
//! cannot extend an inherited `[lints]` table per crate), and the N-3 bans
//! are a clippy.toml in each core crate's directory (Clippy reads it from
//! there). Both are copies, so these tests check that every crate in `core`
//! of `[workspace.metadata.rulesmith]` has the complete set, and prove on a
//! scratch copy that the bans really reject code.
//!
//! US-002 N-3 N-4 N-8

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use common::{boundaries, cargo, log, read, repo_root, run, scratch_workspace};

/// Required crate-level lint attributes of a core crate:
/// (level, only outside tests, lint). A stronger level (`forbid` for
/// `deny`) or an unconditional attribute for a `not(test)` one also counts.
const REQUIRED: [(&str, bool, &str); 11] = [
    ("forbid", false, "unsafe_code"),
    // N-8: no panics in production code.
    ("deny", true, "clippy::unwrap_used"),
    ("deny", true, "clippy::expect_used"),
    ("deny", true, "clippy::panic"),
    ("deny", true, "clippy::indexing_slicing"),
    ("deny", true, "clippy::string_slice"),
    ("deny", true, "clippy::unreachable"),
    // D-4 (US-102): rule values use checked arithmetic, never wrapping.
    ("deny", true, "clippy::arithmetic_side_effects"),
    // N-3: the bans from clippy.toml, not switchable off locally.
    ("forbid", true, "clippy::disallowed_methods"),
    ("forbid", true, "clippy::disallowed_types"),
    ("forbid", true, "clippy::disallowed_macros"),
];

/// Removes `//` comments (lib.rs headers have no string literals with `//`).
fn without_line_comments(code: &str) -> String {
    code.lines()
        .map(|l| l.split_once("//").map_or(l, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every crate-level attribute `#![...]`, with whitespace removed.
fn inner_attributes(code: &str) -> Vec<String> {
    let code: String = without_line_comments(code)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut attrs = Vec::new();
    let mut rest = code.as_str();
    while let Some(start) = rest.find("#![") {
        let body = &rest[start + 3..];
        let mut depth = 1usize;
        let mut end = None;
        for (i, c) in body.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.expect("unbalanced #![ attribute");
        attrs.push(body[..end].to_owned());
        rest = &body[end..];
    }
    attrs
}

/// Splits `a,b(c,d),e` at top-level commas.
fn split_top(list: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut from) = (0usize, 0usize);
    for (i, c) in list.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&list[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&list[from..]);
    parts.into_iter().filter(|p| !p.is_empty()).collect()
}

/// `name(args)` -> (`name`, `args`).
fn call(s: &str) -> Option<(&str, &str)> {
    let open = s.find('(')?;
    let args = s.get(open + 1..s.len().checked_sub(1)?)?;
    s.ends_with(')').then_some((&s[..open], args))
}

/// Lint levels set by the attributes: (level, only outside tests, lint).
/// `cfg_attr` with any other condition is reported as `other`.
fn lint_levels(attrs: &[String]) -> BTreeSet<(String, String, String)> {
    let mut levels = BTreeSet::new();
    for attr in attrs {
        let (cond, inner) = match call(attr) {
            Some(("cfg_attr", args)) => match split_top(args).as_slice() {
                [cond, inner @ ..] => {
                    let cond = if *cond == "not(test)" {
                        "not(test)"
                    } else {
                        "other"
                    };
                    (cond, inner.to_vec())
                }
                [] => continue,
            },
            _ => ("always", vec![attr.as_str()]),
        };
        for item in inner {
            if let Some((level, lints)) = call(item)
                && ["allow", "warn", "expect", "deny", "forbid"].contains(&level)
            {
                for lint in split_top(lints) {
                    levels.insert((level.to_owned(), cond.to_owned(), lint.to_owned()));
                }
            }
        }
    }
    levels
}

/// What is missing or weakened in a lib.rs. Empty means OK.
fn lint_problems(lib_rs: &str) -> Vec<String> {
    let levels = lint_levels(&inner_attributes(lib_rs));
    let mut problems = Vec::new();
    for (level, outside_tests, lint) in REQUIRED {
        let accepted_levels: &[&str] = if level == "deny" {
            &["deny", "forbid"]
        } else {
            &["forbid"]
        };
        let accepted_conds: &[&str] = if outside_tests {
            &["not(test)", "always"]
        } else {
            &["always"]
        };
        let present = levels.iter().any(|(l, c, n)| {
            n == lint
                && accepted_levels.contains(&l.as_str())
                && accepted_conds.contains(&c.as_str())
        });
        if !present {
            let attr = if outside_tests {
                format!("#![cfg_attr(not(test), {level}({lint}))]")
            } else {
                format!("#![{level}({lint})]")
            };
            problems.push(format!("missing {attr}"));
        }
        for (l, c, n) in &levels {
            if n == lint && ["allow", "warn", "expect"].contains(&l.as_str()) {
                problems.push(format!("`{lint}` is weakened to `{l}` ({c})"));
            }
        }
    }
    problems
}

// US-002 N-8 (review of US-001): every core crate has the complete set of
// lint attributes, so a new core crate cannot skip them.
#[test]
fn every_core_crate_has_the_required_lint_attributes() {
    let root = repo_root();
    let mut problems = Vec::new();
    for name in boundaries().core {
        let path = root.join("crates").join(&name).join("src").join("lib.rs");
        if !path.is_file() {
            problems.push(format!("crates/{name}/src/lib.rs is missing"));
            continue;
        }
        for p in lint_problems(&read(&path)) {
            problems.push(format!("crates/{name}/src/lib.rs: {p}"));
        }
    }
    assert!(
        problems.is_empty(),
        "copy the lint attributes of crates/rs-dsl/src/lib.rs:\n  {}",
        problems.join("\n  ")
    );
}

const COMPLETE: &str = r#"
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::unreachable,
        clippy::arithmetic_side_effects
    )
)]
#![cfg_attr(
    not(test),
    forbid(clippy::disallowed_methods, clippy::disallowed_types, clippy::disallowed_macros)
)]
"#;

// US-002 N-8: the attribute check itself reports what is missing.
#[test]
fn lint_attribute_check_reports_missing_and_weakened_lints() {
    assert_eq!(lint_problems(COMPLETE), Vec::<String>::new());

    // Stronger or unconditional variants are fine.
    let stronger = COMPLETE.replace("deny(", "forbid(");
    assert_eq!(lint_problems(&stronger), Vec::<String>::new());
    let unconditional = "#![forbid(unsafe_code)]
        #![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
        #![deny(clippy::indexing_slicing, clippy::string_slice, clippy::unreachable)]
        #![deny(clippy::arithmetic_side_effects)]
        #![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
        #![forbid(clippy::disallowed_macros)]";
    assert_eq!(lint_problems(unconditional), Vec::<String>::new());

    let no_string_slice = COMPLETE.replace("clippy::string_slice,", "");
    assert_eq!(
        lint_problems(&no_string_slice),
        vec!["missing #![cfg_attr(not(test), deny(clippy::string_slice))]"]
    );

    let deny_unsafe = COMPLETE.replace("forbid(unsafe_code)", "deny(unsafe_code)");
    assert_eq!(
        lint_problems(&deny_unsafe),
        vec!["missing #![forbid(unsafe_code)]"]
    );

    let n3_as_deny = COMPLETE.replace(
        "forbid(clippy::disallowed_methods",
        "deny(clippy::disallowed_methods",
    );
    assert_eq!(
        lint_problems(&n3_as_deny).len(),
        3,
        "{:?}",
        lint_problems(&n3_as_deny)
    );

    let commented = COMPLETE.replace("#![forbid(unsafe_code)]", "// #![forbid(unsafe_code)]");
    assert_eq!(
        lint_problems(&commented),
        vec!["missing #![forbid(unsafe_code)]"]
    );

    let other_cfg = COMPLETE.replacen("not(test)", "feature = \"strict\"", 1);
    assert_eq!(lint_problems(&other_cfg).len(), 7);

    let no_checked_arithmetic = COMPLETE.replace(",\n        clippy::arithmetic_side_effects", "");
    assert_eq!(
        lint_problems(&no_checked_arithmetic),
        vec!["missing #![cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]"]
    );

    let weakened = format!("{COMPLETE}\n#![allow(clippy::string_slice)]\n");
    assert_eq!(
        lint_problems(&weakened),
        vec!["`clippy::string_slice` is weakened to `allow` (always)"]
    );

    assert_eq!(lint_problems("").len(), REQUIRED.len());
}

// ---------------------------------------------------------------------------
// clippy.toml of the core: one content, the required bans, and they fire.
// ---------------------------------------------------------------------------

fn clippy_toml(name: &str) -> Option<String> {
    let path = repo_root().join("crates").join(name).join("clippy.toml");
    // Normalise line endings: a Windows checkout may convert them.
    fs::read_to_string(path)
        .ok()
        .map(|s| s.replace("\r\n", "\n"))
}

/// Paths that must be banned: one or more per area named by N-3.
const MUST_BAN: [&str; 30] = [
    "std::fs::read_to_string",
    "std::fs::write",
    "std::fs::File",
    "std::fs::OpenOptions",
    "std::path::Path",
    "std::net::TcpStream",
    "std::net::TcpListener",
    "std::net::UdpSocket",
    "std::net::ToSocketAddrs::to_socket_addrs",
    "std::thread::spawn",
    "std::thread::scope",
    "std::thread::Builder",
    "std::process::Command",
    "std::process::exit",
    "std::time::SystemTime",
    "std::time::Instant",
    "std::time::Instant::now",
    "std::time::SystemTime::now",
    // Deprecated, but still in std on every platform.
    "std::fs::soft_link",
    "std::thread::sleep_ms",
    "std::thread::park_timeout_ms",
    // Platform-specific modules.
    "std::os::unix::fs::symlink",
    "std::os::unix::fs::chown",
    "std::os::unix::fs::chroot",
    "std::os::unix::net::UnixStream",
    "std::os::unix::net::UnixListener",
    "std::os::unix::net::UnixDatagram",
    "std::os::unix::process::parent_id",
    "std::os::windows::fs::symlink_file",
    "std::os::windows::fs::symlink_dir",
];

// US-002 N-3: every core crate has the same clippy.toml with the bans.
#[test]
fn every_core_crate_has_the_same_clippy_toml_with_the_n3_bans() {
    let core = boundaries().core;
    let reference_crate = core.first().expect("at least one core crate").clone();
    let reference = clippy_toml(&reference_crate)
        .unwrap_or_else(|| panic!("crates/{reference_crate}/clippy.toml is missing"));
    for path in MUST_BAN {
        assert!(
            reference.contains(&format!("path = \"{path}\"")),
            "crates/{reference_crate}/clippy.toml does not ban `{path}`"
        );
    }
    for name in &core {
        let copy =
            clippy_toml(name).unwrap_or_else(|| panic!("crates/{name}/clippy.toml is missing"));
        assert!(
            copy == reference,
            "crates/{name}/clippy.toml differs from crates/{reference_crate}/clippy.toml, \
             copy it over"
        );
    }
}

// US-002 N-3: `allow-invalid` silences Clippy's check that a path exists, so
// it is used only where a path cannot exist everywhere: `std::os::<platform>`.
#[test]
fn allow_invalid_is_used_only_for_platform_specific_paths() {
    let core = boundaries().core;
    let reference_crate = core.first().expect("at least one core crate");
    let toml = clippy_toml(reference_crate).expect("clippy.toml");
    let misuse: Vec<&str> = toml
        .lines()
        .filter(|l| {
            !l.trim_start().starts_with('#')
                && l.contains("allow-invalid")
                && !l.contains("path = \"std::os::")
        })
        .collect();
    assert!(
        misuse.is_empty(),
        "crates/{reference_crate}/clippy.toml: `allow-invalid` outside std::os:\n  {}",
        misuse.join("\n  ")
    );
}

/// One target directory for all scratch copies, so that what the core
/// depends on is built once.
fn scratch_target() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("us002-target")
}

/// A scratch copy of the core with `probe` appended to `name`'s lib.rs.
fn scratch_core_with(tag: &str, name: &str, probe: &str) -> std::path::PathBuf {
    let scratch = scratch_workspace(&format!("{tag}-{name}"), &boundaries().core);
    let lib = scratch.join("crates").join(name).join("src").join("lib.rs");
    let mut code = read(&lib);
    code.push_str("\n// US-002 probe injected by the test\n");
    code.push_str(probe);
    fs::write(&lib, code).expect("write lib.rs");
    scratch
}

fn clippy_in(scratch: &Path, name: &str) -> std::process::Output {
    // Without `-D warnings`: the lint levels in lib.rs must bite on their own.
    run(cargo()
        .current_dir(scratch)
        .args(["clippy", "--offline", "-p", name])
        .env("CARGO_TARGET_DIR", scratch_target()))
}

const N3_PROBE: &str = r#"
pub fn us002_probe(s: &str) -> usize {
    let file = std::fs::read_to_string("rules.txt").map_or(0, |t| t.len());
    let path = std::path::Path::new("rules.txt").as_os_str().len();
    let net = std::net::TcpStream::connect("127.0.0.1:1").map_or(0, |_| 1);
    let thread = std::thread::spawn(|| 1).join().map_or(0, |v| v);
    let process = std::process::Command::new("ls").output().map_or(0, |_| 1);
    let clock = std::time::Instant::now().elapsed().as_secs();
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let env = std::env::var("SEED").map_or(0, |v| v.len());
    println!("{}", s);
    let slice = &s[1..];
    file + path + net + thread + process + env + slice.len() + (clock + wall) as usize
}
"#;

// US-002 N-3: files, network, threads, processes, clocks and the host
// environment are rejected in each core crate, and so is slicing a string
// (US-001 review). Also proves clippy.toml has no invalid paths.
#[test]
fn core_crates_reject_files_network_threads_processes_and_clocks() {
    for name in boundaries().core {
        let scratch = scratch_core_with("n3", &name, N3_PROBE);
        let out = clippy_in(&scratch, &name);
        let text = log(&out);
        assert!(
            !out.status.success(),
            "{name}: clippy accepted I/O in the core\n{text}"
        );
        for needle in [
            "use of a disallowed method `std::fs::read_to_string`",
            "use of a disallowed type `std::path::Path`",
            "use of a disallowed type `std::net::TcpStream`",
            "use of a disallowed method `std::thread::spawn`",
            "use of a disallowed type `std::process::Command`",
            "use of a disallowed type `std::time::Instant`",
            "use of a disallowed type `std::time::SystemTime`",
            "use of a disallowed method `std::env::var`",
            "use of a disallowed macro `std::println`",
            "index.html#string_slice",
        ] {
            assert!(text.contains(needle), "{name}: expected `{needle}`\n{text}");
        }
        // Clippy warns about entries it cannot resolve; there must be none.
        assert!(
            !text.contains("clippy.toml:"),
            "{name}: clippy.toml has an invalid entry\n{text}"
        );
    }
}

// US-002 N-3: the ban is `forbid`, a local `allow` cannot undo it.
#[test]
fn core_crates_n3_ban_cannot_be_allowed_locally() {
    const ALLOWED: &str = r#"
#[allow(clippy::disallowed_methods)]
pub fn us002_probe() -> usize {
    std::fs::read("rules.txt").map_or(0, |b| b.len())
}
"#;
    for name in boundaries().core {
        let scratch = scratch_core_with("n3-allow", &name, ALLOWED);
        let out = clippy_in(&scratch, &name);
        let text = log(&out);
        assert!(
            !out.status.success(),
            "{name}: `allow(clippy::disallowed_methods)` overrode the ban\n{text}"
        );
        assert!(
            text.contains("E0453") || text.contains("incompatible with previous forbid"),
            "{name}: expected E0453 (forbid overruled)\n{text}"
        );
    }
}

// US-002 N-3: the bans do not touch code that only computes, the way the
// engine will.
#[test]
fn core_crates_accept_pure_code() {
    const PURE: &str = r#"
pub fn us002_probe(s: &str) -> Option<usize> {
    let mut m = std::collections::BTreeMap::new();
    for (i, w) in s.split(' ').enumerate() {
        m.insert(w.to_owned(), i);
    }
    let d = core::time::Duration::from_secs(1);
    // Checked arithmetic: the core denies clippy::arithmetic_side_effects.
    s.get(1..)
        .and_then(|t| t.len().checked_add(m.len()))
        .and_then(|n| n.checked_add(usize::try_from(d.as_secs()).ok()?))
}
"#;
    for name in boundaries().core {
        let scratch = scratch_core_with("pure", &name, PURE);
        let out = run(cargo()
            .current_dir(&scratch)
            .args(["clippy", "--offline", "-p", &name, "--", "-D", "warnings"])
            .env("CARGO_TARGET_DIR", scratch_target()));
        assert!(
            out.status.success(),
            "{name}: pure code rejected\n{}",
            log(&out)
        );
    }
}

// US-002 N-3: the Windows-only entries of clippy.toml resolve and fire on
// Windows (on the other systems they carry `allow-invalid`). Runs in the
// Windows job of CI.
#[cfg(windows)]
#[test]
fn core_crates_reject_windows_specific_file_functions() {
    const WINDOWS_PROBE: &str = r#"
pub fn us002_probe() -> bool {
    std::os::windows::fs::symlink_file("a", "b").is_ok()
        && std::os::windows::fs::symlink_dir("c", "d").is_ok()
}
"#;
    for name in boundaries().core {
        let scratch = scratch_core_with("n3-windows", &name, WINDOWS_PROBE);
        let out = clippy_in(&scratch, &name);
        let text = log(&out);
        assert!(
            !out.status.success(),
            "{name}: clippy accepted symlinks\n{text}"
        );
        for needle in [
            "use of a disallowed method `std::os::windows::fs::symlink_file`",
            "use of a disallowed method `std::os::windows::fs::symlink_dir`",
        ] {
            assert!(text.contains(needle), "{name}: expected `{needle}`\n{text}");
        }
    }
}
