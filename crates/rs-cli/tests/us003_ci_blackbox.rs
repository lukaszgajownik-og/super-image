//! US-003 acceptance tests (black box, Tester): CI on three systems and WASM.
//!
//! GitHub Actions cannot run here, so these tests check what can be checked
//! locally and on every CI runner:
//!
//! - the commands from `.github/workflows/ci.yml`, taken from the file and
//!   run as written, pass (the `Cargo.lock` check and the wasm32 build), and
//!   the lock check really rejects a stale lock file;
//! - the pinned toolchain is the one that actually runs, it provides the
//!   components and the target the workflow needs, and every package
//!   declares the same `rust-version`;
//! - the files the workflow relies on are tracked by git, and
//!   `.gitattributes` really gives LF checkouts on a Windows-like git
//!   configuration (`core.autocrlf=true`, `core.eol=crlf`) without touching
//!   binary files.
//!
//! The structure of the workflow (valid YAML, matrix, triggers, pinned
//! actions, every step run verbatim) is checked by `tests/ci/check_workflow.py`,
//! because a YAML parser would be a new dependency of the workspace.
//!
//! US-003 N-3 N-7 N-10

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const CORE: [&str; 3] = ["rs-dsl", "rs-engine", "rs-bots"];
const WASM: &str = "wasm32-unknown-unknown";

// ---------------------------------------------------------------- helpers

fn workspace_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("rs-cli lives in <root>/crates/rs-cli");
    assert!(
        root.join("Cargo.toml").is_file(),
        "no Cargo.toml in {}",
        root.display()
    );
    root.to_path_buf()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn text(out: &Output) -> String {
    format!(
        "status: {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A fresh, empty directory under the system temp dir.
fn temp_dir(tag: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "rs-us003-{tag}-{}-{nanos}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// A command for a tool that the rustup proxy resolves. Settings of the
/// outer `cargo test` are removed, so that `rust-toolchain.toml` alone
/// decides the toolchain, exactly as on a CI runner.
fn tool(program: &str) -> Command {
    let mut cmd = Command::new(program);
    for var in [
        "RUSTUP_TOOLCHAIN",
        "RUSTUP_TOOLCHAIN_SOURCE",
        "RUSTC",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

/// Single-line commands of every `run:` step of the workflow, in order.
/// Block scalars (`run: |`) are split into their lines.
fn workflow_commands() -> Vec<String> {
    let yml = read(&workspace_root().join(".github/workflows/ci.yml"));
    let lines: Vec<&str> = yml.lines().collect();
    let mut cmds = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start().trim_start_matches("- ");
        if let Some(rest) = trimmed.strip_prefix("run:") {
            let rest = rest.trim();
            if rest == "|" || rest == ">" || rest.starts_with("|-") || rest.starts_with(">-") {
                let indent = line.len() - line.trim_start().len();
                i += 1;
                while i < lines.len() {
                    let l = lines[i];
                    let li = l.len() - l.trim_start().len();
                    if !l.trim().is_empty() && li <= indent {
                        break;
                    }
                    if !l.trim().is_empty() && !l.trim_start().starts_with('#') {
                        cmds.push(l.trim().to_string());
                    }
                    i += 1;
                }
                continue;
            }
            cmds.push(rest.to_string());
        }
        i += 1;
    }
    assert!(!cmds.is_empty(), "no `run:` steps found in ci.yml");
    cmds
}

/// The one workflow command that satisfies `pred`.
fn workflow_command(what: &str, pred: impl Fn(&str) -> bool) -> String {
    let found: Vec<String> = workflow_commands()
        .into_iter()
        .filter(|c| pred(c))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "expected exactly one workflow step for {what}, found {found:?}"
    );
    found.into_iter().next().unwrap_or_default()
}

/// Turns a simple shell command line into a `Command` without a shell (Git
/// Bash is not guaranteed to be the `bash` on PATH of a Windows test run).
/// Only plain words and a final `> file` redirect are accepted, so that the
/// command really runs as written.
fn command_from_line(line: &str) -> Command {
    let mut words: Vec<&str> = Vec::new();
    let mut it = line.split_whitespace();
    while let Some(w) = it.next() {
        if w == ">" {
            let target = it.next().expect("redirect target");
            assert_eq!(target, "/dev/null", "unexpected redirect in `{line}`");
            assert!(it.next().is_none(), "words after redirect in `{line}`");
            break;
        }
        assert!(
            !w.contains(['\'', '"', '|', '&', ';', '$', '`', '<', '>']),
            "`{line}` needs a shell; this test only runs plain commands"
        );
        words.push(w);
    }
    let (program, args) = words.split_first().expect("empty command");
    let mut cmd = tool(program);
    cmd.args(args);
    cmd
}

fn pinned_channel() -> String {
    let toml = read(&workspace_root().join("rust-toolchain.toml"));
    let line = toml
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .find(|l| l.starts_with("channel"))
        .expect("rust-toolchain.toml has a `channel`");
    let value = line
        .split_once('=')
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
        .expect("channel = \"...\"");
    let parts: Vec<&str> = value.split('.').collect();
    assert!(
        parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
        "channel must be an exact x.y.z version, got `{value}`"
    );
    value
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for entry in fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        let src = entry.path();
        let dst = to.join(&name);
        if src.is_dir() {
            copy_tree(&src, &dst);
        } else {
            fs::copy(&src, &dst).expect("copy file");
        }
    }
}

/// A copy of the workspace manifests and sources, enough for `cargo metadata`.
fn workspace_copy(tag: &str) -> PathBuf {
    let root = workspace_root();
    let dir = temp_dir(tag);
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        fs::copy(root.join(f), dir.join(f)).expect("copy root file");
    }
    copy_tree(&root.join("crates"), &dir.join("crates"));
    // Workspace members outside crates/ (US-202).
    copy_tree(&root.join("reference"), &dir.join("reference"));
    dir
}

fn lock_check_in(dir: &Path) -> Output {
    let line = workflow_command("the Cargo.lock check", |c| {
        c.starts_with("cargo metadata") && c.contains("--locked")
    });
    command_from_line(&line)
        .current_dir(dir)
        .output()
        .expect("start cargo metadata")
}

fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir);
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

/// Git with no system or user configuration, for throw-away repositories.
fn hermetic_git(dir: &Path, empty_config: &Path) -> Command {
    let mut cmd = git(dir);
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", empty_config)
        .args([
            "-c",
            "user.name=US-003 test",
            "-c",
            "user.email=us003@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ]);
    cmd
}

fn ok(cmd: &mut Command) -> Output {
    let out = cmd.output().expect("start command");
    assert!(out.status.success(), "{cmd:?} failed\n{}", text(&out));
    out
}

/// `true` when the workspace is a git checkout; tests that need git return
/// early (with a note) for a source tarball.
fn in_git_checkout() -> bool {
    let ok = git(&workspace_root())
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("note: not a git checkout, skipping");
    }
    ok
}

// ------------------------------------------------- workflow commands run

// US-003 N-7: the lock check from the workflow passes on this commit.
#[test]
fn workflow_lock_check_passes_as_written() {
    let out = lock_check_in(&workspace_root());
    assert!(
        out.status.success(),
        "lock check from ci.yml fails:\n{}",
        text(&out)
    );
}

// US-003 N-7: the lock check is not a no-op: a lock file that does not match
// the manifests makes the very same command fail.
#[test]
fn workflow_lock_check_rejects_stale_lock_files() {
    // Control: an untouched copy passes, so failures below are caused only
    // by the change.
    let dir = workspace_copy("lock-ok");
    let out = lock_check_in(&dir);
    assert!(
        out.status.success(),
        "untouched copy fails:\n{}",
        text(&out)
    );
    let _ = fs::remove_dir_all(&dir);

    // 1. A workspace member is missing from Cargo.lock.
    let dir = workspace_copy("lock-missing");
    let lock = read(&dir.join("Cargo.lock"));
    let marker = "[[package]]\nname = \"rs-cli\"\n";
    let start = lock.find(marker).expect("rs-cli is in Cargo.lock");
    let end = lock[start + marker.len()..]
        .find("[[package]]")
        .map(|e| start + marker.len() + e)
        .unwrap_or(lock.len());
    let stale = format!("{}{}", &lock[..start], &lock[end..]);
    fs::write(dir.join("Cargo.lock"), stale).expect("write lock");
    let out = lock_check_in(&dir);
    assert!(
        !out.status.success(),
        "lock without rs-cli accepted:\n{}",
        text(&out)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--locked"),
        "the error should say why (--locked):\n{}",
        text(&out)
    );
    let _ = fs::remove_dir_all(&dir);

    // 2. The workspace version was bumped without updating Cargo.lock.
    let dir = workspace_copy("lock-version");
    let manifest = read(&dir.join("Cargo.toml"));
    assert!(
        manifest.contains("version = \"0.1.0\""),
        "workspace version moved; update test"
    );
    fs::write(
        dir.join("Cargo.toml"),
        manifest.replacen("version = \"0.1.0\"", "version = \"0.1.1\"", 1),
    )
    .expect("write manifest");
    let out = lock_check_in(&dir);
    assert!(
        !out.status.success(),
        "bumped version accepted:\n{}",
        text(&out)
    );
    let _ = fs::remove_dir_all(&dir);
}

// US-003 N-3: the wasm32 step from the workflow, run as written, builds the
// core crates for wasm32-unknown-unknown. A separate target directory keeps
// it independent of the outer `cargo test`.
#[test]
fn workflow_wasm_step_builds_core_crates_for_wasm32() {
    let line = workflow_command("the wasm32 build", |c| c.contains(WASM));
    assert!(
        line.starts_with("cargo build"),
        "wasm step is not a cargo build: `{line}`"
    );
    for krate in CORE {
        assert!(
            line.split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|w| w == ["-p", krate]),
            "wasm step does not build {krate}: `{line}`"
        );
    }
    let target_dir = temp_dir("wasm-target");
    let out = command_from_line(&line)
        .current_dir(workspace_root())
        .env("CARGO_TARGET_DIR", &target_dir)
        .output()
        .expect("start cargo build");
    assert!(out.status.success(), "wasm step fails:\n{}", text(&out));
    for krate in CORE {
        let rlib = target_dir
            .join(WASM)
            .join("debug")
            .join(format!("lib{}.rlib", krate.replace('-', "_")));
        assert!(rlib.is_file(), "no wasm32 artefact {}", rlib.display());
    }
    let _ = fs::remove_dir_all(&target_dir);
}

// ------------------------------------------------- toolchain consistency

// US-003 N-7: the pinned toolchain is the one that runs in the repository,
// and it is not overridden by anything but rust-toolchain.toml.
#[test]
fn pinned_toolchain_is_the_active_one() {
    let channel = pinned_channel();
    let root = workspace_root();

    let out = ok(tool("rustc").arg("--version").current_dir(&root));
    let version = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        version.starts_with(&format!("rustc {channel} ")),
        "rustc in the repo is `{}`, rust-toolchain.toml pins {channel}",
        version.trim()
    );

    let out = ok(tool("cargo").arg("--version").current_dir(&root));
    let version = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        version.starts_with(&format!("cargo {channel} ")),
        "cargo in the repo is `{}`, rust-toolchain.toml pins {channel}",
        version.trim()
    );

    let out = ok(tool("rustup")
        .args(["show", "active-toolchain"])
        .current_dir(&root));
    let active = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        active.starts_with(&format!("{channel}-")) && active.contains("rust-toolchain.toml"),
        "active toolchain should be {channel} chosen by rust-toolchain.toml, got `{}`",
        active.trim()
    );
}

// US-003 N-3 N-7: the pinned toolchain provides what the workflow steps
// need: rustfmt, clippy and the wasm32 target (CI installs nothing else).
#[test]
fn pinned_toolchain_provides_fmt_clippy_and_wasm32() {
    let root = workspace_root();
    let out = ok(tool("rustup")
        .args(["component", "list", "--installed"])
        .current_dir(&root));
    let components = String::from_utf8_lossy(&out.stdout).to_string();
    for c in ["rustfmt", "clippy"] {
        assert!(
            components.lines().any(|l| l.starts_with(&format!("{c}-"))),
            "{c} is not installed for the pinned toolchain:\n{components}"
        );
    }
    let out = ok(tool("rustup")
        .args(["target", "list", "--installed"])
        .current_dir(&root));
    let targets = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        targets.lines().any(|l| l.trim() == WASM),
        "{WASM} is not installed for the pinned toolchain:\n{targets}"
    );
    // The tools start (a broken proxy or missing component fails here).
    ok(tool("cargo").args(["fmt", "--version"]).current_dir(&root));
    ok(tool("cargo")
        .args(["clippy", "--version"])
        .current_dir(&root));
}

// US-003 N-7: Cargo itself reports the same rust-version for every package
// of the workspace, and it equals the pinned channel (no crate forgot to
// inherit it, no crate overrides it).
#[test]
fn every_package_has_rust_version_equal_to_the_pinned_channel() {
    let channel = pinned_channel();
    let out = ok(tool("cargo")
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .current_dir(workspace_root()));
    let json = String::from_utf8_lossy(&out.stdout).to_string();
    let total = json.matches("\"rust_version\":").count();
    let pinned = json
        .matches(&format!("\"rust_version\":\"{channel}\""))
        .count();
    let members = json.matches("\"manifest_path\":").count();
    assert!(
        members >= 9,
        "expected at least 9 packages, metadata lists {members}"
    );
    assert_eq!(total, members, "some package has no rust_version field");
    assert_eq!(
        pinned, members,
        "{} of {members} packages have rust-version {channel}",
        pinned
    );
}

// ------------------------------------------------------------ git and LF

// US-003 N-10: everything the workflow reads on a fresh checkout is tracked
// and not ignored (an untracked Cargo.lock would make `--locked` fail on CI
// only).
#[test]
fn files_used_by_the_workflow_are_tracked_by_git() {
    if !in_git_checkout() {
        return;
    }
    let root = workspace_root();
    let files = [
        ".github/workflows/ci.yml",
        ".gitattributes",
        "rust-toolchain.toml",
        "Cargo.toml",
        "Cargo.lock",
    ];
    let out = git(&root)
        .args(["ls-files", "--error-unmatch", "--"])
        .args(files)
        .output()
        .expect("start git");
    assert!(out.status.success(), "not tracked by git:\n{}", text(&out));
    let out = git(&root)
        .args(["check-ignore", "--no-index", "--"])
        .args(files)
        .output()
        .expect("start git");
    assert!(
        out.stdout.is_empty(),
        "ignored by .gitignore: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

// US-003 N-10: git resolves the attributes as intended: text with LF for
// source, manifests, docs, workflow and game files; binary for images and
// wasm.
#[test]
fn gitattributes_resolve_to_lf_for_text_and_binary_for_blobs() {
    if !in_git_checkout() {
        return;
    }
    let text_paths = [
        "Cargo.toml",
        "Cargo.lock",
        "crates/rs-cli/src/main.rs",
        ".github/workflows/ci.yml",
        "docs/user-stories.md",
        "games/nim/nim.rsg",
        "games/new/rules.txt",
        "reference/x.json",
    ];
    let out = ok(git(&workspace_root())
        .args(["check-attr", "text", "eol", "--"])
        .args(text_paths));
    let attrs = String::from_utf8_lossy(&out.stdout).to_string();
    for p in text_paths {
        assert!(
            attrs.contains(&format!("{p}: eol: lf")),
            "{p} is not eol=lf:\n{attrs}"
        );
        assert!(
            attrs.contains(&format!("{p}: text: auto"))
                || attrs.contains(&format!("{p}: text: set")),
            "{p} is not text:\n{attrs}"
        );
    }
    let binary_paths = [
        "docs/a.png",
        "docs/b.jpg",
        "web/pkg/core.wasm",
        "docs/c.pdf",
    ];
    let out = ok(git(&workspace_root())
        .args(["check-attr", "text", "diff", "--"])
        .args(binary_paths));
    let attrs = String::from_utf8_lossy(&out.stdout).to_string();
    for p in binary_paths {
        assert!(
            attrs.contains(&format!("{p}: text: unset")),
            "{p} is not binary:\n{attrs}"
        );
        assert!(
            attrs.contains(&format!("{p}: diff: unset")),
            "{p} is diffed as text:\n{attrs}"
        );
    }
}

// US-003 N-10: every tracked text file is stored with LF in the index, so a
// checkout with `eol=lf` is clean and `git add --renormalize` changes nothing.
#[test]
fn tracked_text_files_are_stored_with_lf() {
    if !in_git_checkout() {
        return;
    }
    let out = ok(git(&workspace_root()).args(["ls-files", "--eol"]));
    let listing = String::from_utf8_lossy(&out.stdout).to_string();
    let bad: Vec<&str> = listing
        .lines()
        .filter(|l| l.starts_with("i/crlf") || l.starts_with("i/mixed"))
        .collect();
    assert!(
        bad.is_empty(),
        "files stored with CRLF in git:\n{}",
        bad.join("\n")
    );
}

// US-003 N-10: the repository's .gitattributes gives LF working copies even
// with the default git settings of Windows (`core.autocrlf=true`) or with
// `core.eol=crlf`, and leaves binary files byte for byte. A control repo
// without the attributes shows that the setup really converts.
#[test]
fn gitattributes_keep_lf_on_a_windows_like_checkout() {
    let base = temp_dir("eol");
    let empty_config = base.join("empty.gitconfig");
    fs::write(&empty_config, "").expect("write empty config");

    let source_text = "fn main() {\n    println!(\"hi\");\n}\n";
    let png: &[u8] = &[
        0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 1, b'\n', 2,
    ];
    let attributes = read(&workspace_root().join(".gitattributes"));

    let make_repo = |name: &str, with_attributes: bool| -> PathBuf {
        let repo = base.join(name);
        fs::create_dir_all(repo.join("src")).expect("mkdir");
        fs::write(repo.join("src/main.rs"), source_text).expect("write rs");
        fs::write(repo.join("logo.png"), png).expect("write png");
        if with_attributes {
            fs::write(repo.join(".gitattributes"), &attributes).expect("write attributes");
        }
        ok(hermetic_git(&repo, &empty_config).args(["init", "-q"]));
        ok(hermetic_git(&repo, &empty_config).args(["add", "-A"]));
        ok(hermetic_git(&repo, &empty_config).args(["commit", "-q", "-m", "init"]));
        repo
    };
    let clone = |repo: &Path, name: &str, setting: &str| -> PathBuf {
        let dst = base.join(name);
        ok(hermetic_git(&base, &empty_config).args([
            "clone",
            "-q",
            "-c",
            setting,
            &repo.to_string_lossy(),
            &dst.to_string_lossy(),
        ]));
        dst
    };

    // Control: without the attributes autocrlf turns LF into CRLF.
    let plain = make_repo("plain", false);
    let control = clone(&plain, "plain-autocrlf", "core.autocrlf=true");
    assert!(
        read(&control.join("src/main.rs")).contains("\r\n"),
        "control: git did not convert line endings, the test proves nothing"
    );

    let repo = make_repo("with-attributes", true);
    for (name, setting) in [
        ("autocrlf", "core.autocrlf=true"),
        ("eol-crlf", "core.eol=crlf"),
    ] {
        let dst = clone(&repo, name, setting);
        let rs = fs::read(dst.join("src/main.rs")).expect("read rs");
        assert!(
            !rs.contains(&b'\r'),
            "{setting}: src/main.rs checked out with CR: {:?}",
            String::from_utf8_lossy(&rs)
        );
        assert_eq!(rs, source_text.as_bytes(), "{setting}: source changed");
        assert_eq!(
            fs::read(dst.join("logo.png")).expect("read png"),
            png,
            "{setting}: binary file was modified on checkout"
        );
        let status = ok(hermetic_git(&dst, &empty_config).args(["status", "--porcelain"]));
        assert!(
            status.stdout.is_empty(),
            "{setting}: fresh checkout is dirty: {}",
            String::from_utf8_lossy(&status.stdout)
        );
    }

    // A file committed with CRLF from a Windows editor is normalised to LF.
    let crlf_file = repo.join("src/lib.rs");
    fs::write(&crlf_file, "pub fn f() {}\r\npub fn g() {}\r\n").expect("write crlf");
    ok(hermetic_git(&repo, &empty_config).args(["add", "src/lib.rs"]));
    let staged = ok(hermetic_git(&repo, &empty_config).args(["show", ":src/lib.rs"]));
    assert!(
        !staged.stdout.contains(&b'\r'),
        "CRLF file stored with CR in git: {:?}",
        String::from_utf8_lossy(&staged.stdout)
    );

    let _ = fs::remove_dir_all(&base);
}
