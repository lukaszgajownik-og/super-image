//! US-103 D-5 N-8 (tester): property tests of the formatter, black box.
//!
//! Written from the US-103 criteria, sections 3.10 and 13.1 of
//! `docs/dsl-spec.md` and the public API (`format`, `format_source`,
//! `MAX_WIDTH`), before reading the implementation. The files come from
//! the tester's own generator (`tester_common/gen103.rs`), not the
//! implementer's, plus random edits of generated and corpus files.
//!
//! For every file the parser accepts:
//! - `parse(format(x)) == parse(x)` (equality without spans, section 13.1);
//! - `format(parse(format(x))) == format(x)` (idempotence on the text);
//! - the output looks canonical: LF only, one final newline, no tabs or
//!   trailing whitespace outside comments and strings, two spaces per
//!   level, comments two spaces after code, no blank line after `{` or
//!   before `}`, never two blank lines in a row;
//! - CRLF and a BOM on the input change nothing;
//! - `format_source` agrees with `parse` + `format` and never panics.

mod tester_common;

use proptest::prelude::*;
use tester_common::gen103::{self, Gen};
use tester_common::*;

/// The code part of a canonical line and its comment, if any: the first
/// `//` outside a string literal starts the comment.
fn split_comment(line: &str) -> (&str, Option<&str>) {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes.get(i + 1) == Some(&b'/') => {
                return (&line[..i], Some(&line[i..]));
            }
            _ => {}
        }
        i += 1;
    }
    (line, None)
}

/// The code part without the contents of string literals.
fn without_strings(code: &str) -> String {
    let mut out = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in code.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
                out.push('"');
            }
        } else {
            if ch == '"' {
                in_string = true;
            }
            out.push(ch);
        }
    }
    out
}

/// Section 3.10, the parts that can be checked line by line.
fn check_shape(text: &str) -> Result<(), String> {
    if !text.ends_with('\n') || text.ends_with("\n\n") {
        return Err("the file must end with exactly one newline".into());
    }
    if text.starts_with('\u{feff}') {
        return Err("the output starts with a BOM".into());
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let lines = &lines[..lines.len() - 1];
    let mut prev_blank = false;
    let mut prev_code = String::new();
    let mut seen_header = false;
    for (n, line) in lines.iter().enumerate() {
        let at = |msg: &str| format!("line {}: {msg}: {line:?}", n + 1);
        if line.is_empty() {
            if prev_blank {
                return Err(at("two blank lines in a row"));
            }
            if prev_code.ends_with('{') {
                return Err(at("blank line directly after `{`"));
            }
            prev_blank = true;
            continue;
        }
        let (code, comment) = split_comment(line);
        let bare = without_strings(code);
        if bare.contains('\t') || bare.contains('\r') {
            return Err(at("tab or CR outside comments and strings"));
        }
        let indent = code.len() - code.trim_start_matches(' ').len();
        if indent % 2 != 0 {
            return Err(at("indentation is not a multiple of two spaces"));
        }
        let trimmed = code.trim();
        if comment.is_some() && !trimmed.is_empty() {
            if !code.ends_with("  ") || code.ends_with("   ") {
                return Err(at("a trailing comment must be two spaces after the code"));
            }
        } else if comment.is_none() && code.ends_with(char::is_whitespace) {
            return Err(at("trailing whitespace"));
        }
        if trimmed.starts_with('}') && prev_blank {
            return Err(at("blank line directly before `}`"));
        }
        if !seen_header && !trimmed.is_empty() {
            if trimmed != "dsl 0" {
                return Err(at("the first line of code must be `dsl 0`"));
            }
            seen_header = true;
            if let Some(next) = lines.get(n + 1)
                && !next.is_empty()
            {
                return Err(at("`dsl 0` must be followed by one blank line"));
            }
        }
        if !trimmed.is_empty() {
            prev_code = trimmed.to_owned();
        }
        prev_blank = false;
    }
    Ok(())
}

/// All properties of a source the parser accepts. `Ok(false)` when the
/// parser rejects it (nothing to check).
fn check_all(source: &str, strict_text: bool) -> Result<bool, String> {
    let Ok(ast) = rs_dsl::parse(source) else {
        return Ok(false);
    };
    let out = rs_dsl::format(&ast);
    let again = rs_dsl::parse(&out).map_err(|d| {
        format!("the output does not parse: {d:?}\n--- source ---\n{source}\n--- output ---\n{out}")
    })?;
    if again != ast {
        return Err(format!(
            "parse(format(x)) != parse(x): first difference (source vs output) {}\n--- source ---\n{source}\n--- output ---\n{out}",
            first_difference(&stripped(&ast), &stripped(&again), "")
                .unwrap_or_else(|| "none in JSON".into()),
        ));
    }
    let out2 = rs_dsl::format(&again);
    if out2 != out {
        return Err(format!(
            "format is not idempotent\n--- source ---\n{source}\n--- first ---\n{out}\n--- second ---\n{out2}"
        ));
    }
    match rs_dsl::format_source(source) {
        Ok(t) if t == out => {}
        other => return Err(format!("format_source disagrees with format: {other:?}")),
    }
    if strict_text {
        check_shape(&out)
            .map_err(|e| format!("{e}\n--- source ---\n{source}\n--- output ---\n{out}"))?;
    }
    Ok(true)
}

/// The first place where two JSON values differ, as a pointer and both
/// values, so that a failure names the trivia that moved.
fn first_difference(a: &serde_json::Value, b: &serde_json::Value, path: &str) -> Option<String> {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            keys.into_iter().find_map(|k| match (x.get(k), y.get(k)) {
                (Some(p), Some(q)) => first_difference(p, q, &format!("{path}/{k}")),
                (p, q) => Some(format!("{path}/{k}: {p:?} vs {q:?}")),
            })
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .find_map(|(i, (p, q))| first_difference(p, q, &format!("{path}/{i}"))),
        _ if a == b => None,
        _ => Some(format!("{path}: {a} vs {b}")),
    }
}

fn stripped(p: &rs_dsl::Program) -> serde_json::Value {
    let mut v = to_json(p);
    strip_spans(&mut v);
    v
}

/// Random edits that keep most files valid but far from canonical.
fn mutate(source: &str, rng: &mut gen103::Rng) -> String {
    let mut lines: Vec<String> = source.split('\n').map(str::to_owned).collect();
    for _ in 0..1 + rng.below(4) {
        let i = rng.below(lines.len());
        match rng.below(10) {
            0 => lines.insert(i, String::new()),
            1 => lines.insert(i, "// inserted".into()),
            2 => {
                let l = lines[i].clone();
                lines[i] = format!("\t{}  ", l.trim());
            }
            3 => lines[i] = lines[i].replace(", ", ",\n"),
            4 => lines[i] = lines[i].replacen('(', "(\n", 1),
            5 => lines[i] = lines[i].replace(": ", ":"),
            6 => lines[i] = lines[i].replace(" {", "{"),
            7 => {
                if !lines[i].contains("//") {
                    lines[i].push_str(" //x");
                }
            }
            8 => lines[i] = lines[i].replace(" = ", "="),
            _ => {
                if i > 0 && lines[i].trim() == "}" {
                    // Join a closing brace to the line above: `x }`.
                    let l = lines.remove(i);
                    lines[i - 1].push(' ');
                    lines[i - 1].push_str(l.trim());
                }
            }
        }
    }
    lines.join("\n")
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1500,
        // Seeds shrink to nothing useful; the failure prints the file.
        failure_persistence: None,
        max_shrink_iters: 0,
        ..ProptestConfig::default()
    })]

    // US-103 D-5: the two criteria of the story on generated files. Every
    // generated file must parse: a file the parser rejects is a bug of the
    // generator or of the parser, so the test says which seed.
    // Fails today on files with an empty `require` followed by a blank line
    // (`us103_t_bug_blank_line_after_removed_empty_require`); with that
    // case left out of the generator, 40 000 generated and 40 000 edited
    // files passed.
    #[test]
    fn us103_t_generated_files_round_trip(seed in any::<u64>()) {
        let source = gen103::file(seed);
        let parsed = check_all(&source, true).map_err(TestCaseError::fail)?;
        prop_assert!(
            parsed,
            "seed {seed}: the generator made a file the parser rejects: {:?}\n{source}",
            rs_dsl::parse(&source).err()
        );
    }

    // US-103 D-5 section 3.1: CRLF line ends and a BOM give the same text as
    // LF, and the output has neither.
    #[test]
    fn us103_t_crlf_and_bom_change_nothing(seed in any::<u64>()) {
        let source = gen103::file(seed);
        let lf = rs_dsl::format_source(&source).map_err(|d| TestCaseError::fail(format!("{d:?}")))?;
        let crlf = source.replace('\n', "\r\n");
        let bom = format!("\u{feff}{}", source.trim_start_matches('\u{feff}'));
        prop_assert_eq!(rs_dsl::format_source(&crlf).ok(), Some(lf.clone()));
        prop_assert_eq!(rs_dsl::format_source(&bom).ok(), Some(lf.clone()));
        prop_assert!(!lf.contains('\r'));
    }

    // US-103 D-5 N-8: random edits of generated files. Whatever still
    // parses must round-trip; nothing may panic. Fails today for the same
    // reason as the test above.
    #[test]
    fn us103_t_edited_files_round_trip(seed in any::<u64>()) {
        let source = gen103::file(seed);
        let mut rng = gen103::Rng::new(seed ^ 0x5eed);
        let edited = mutate(&source, &mut rng);
        check_all(&edited, true).map_err(TestCaseError::fail)?;
    }

    // US-103 D-5 N-8: the same edits on the corpus and on the tester's
    // every-construct file.
    #[test]
    fn us103_t_edited_corpus_round_trips(seed in any::<u64>(), which in 0usize..3) {
        let base = [nim(), war(), EVERYTHING][which];
        let mut rng = gen103::Rng::new(seed);
        let edited = mutate(base, &mut rng);
        check_all(&edited, true).map_err(TestCaseError::fail)?;
    }

    // US-103 N-8: `format_source` never panics, whatever the text, and a
    // text it accepts formats to a fixed point. (`///` and `\r` are not
    // among the appended texts: they make the comments of the two known
    // bugs, which the tests below cover.)
    #[test]
    fn us103_t_format_source_never_panics(seed in any::<u64>(), cut in 0usize..400) {
        let source = gen103::file(seed);
        // Cut the file anywhere (on a char boundary) and append garbage.
        let mut end = cut.min(source.len());
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        // Never inside a comment: a cut `//` comment can start with `/`,
        // the case of a known bug that other tests cover.
        let line_start = source[..end].rfind('\n').map_or(0, |i| i + 1);
        if let Some(i) = source[line_start..end].find("//") {
            end = line_start + i;
        }
        // Nor right after a `/`, which the appended `//` would turn into `///`.
        while source[..end].ends_with('/') {
            end -= 1;
        }
        let text = format!("{}{}", &source[..end], ["", "}", "{", "(", "\"", "//", "@"][cut % 7]);
        if let Ok(out) = rs_dsl::format_source(&text) {
            prop_assert_eq!(rs_dsl::format_source(&out).ok(), Some(out.clone()));
        }
    }
}

/// Generates files whose comments come from `texts` as well as the clean
/// ones: only comments after code when `inline_only`, all comments
/// otherwise.
fn file_with_comments(seed: u64, texts: &[&'static str], inline_only: bool) -> String {
    let mut g = Gen::new(seed);
    for _ in 0..6 {
        g.inline.extend_from_slice(texts);
        if !inline_only {
            g.comments.extend_from_slice(texts);
        }
    }
    g.trivia = 50;
    g.noise = 50;
    g.file()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1000,
        // Seeds shrink to nothing useful; the failure prints the file.
        failure_persistence: None,
        max_shrink_iters: 0,
        ..ProptestConfig::default()
    })]

    // US-103 D-5 section 3.4 / 13.1: `///` after code (a comment with the
    // text `/ x`) must either be rejected by the parser (the decided fix:
    // E1031 in the lexer; `check_all` skips files the parser rejects) or
    // survive the formatter. Fails today, see `us103_t_cases.rs`.
    #[test]
    fn us103_t_comments_starting_with_a_slash_round_trip(seed in any::<u64>()) {
        let source = file_with_comments(seed, gen103::SLASH_COMMENTS, true);
        check_all(&source, false).map_err(TestCaseError::fail)?;
    }

    // US-103 D-5 section 3.1: a comment that ends in `\r` (a line end
    // `\r\r\n`, or a CR at the end of the file) must survive the formatter.
    // Fails today, see `us103_t_cases.rs`.
    #[test]
    fn us103_t_comments_ending_with_cr_round_trip(seed in any::<u64>()) {
        let source = file_with_comments(seed, gen103::CR_COMMENTS, false);
        check_all(&source, false).map_err(TestCaseError::fail)?;
    }
}

// US-103: the generator itself is deterministic and reaches the constructs
// it claims to (a weak generator would make the properties pass vacuously).
#[test]
fn us103_t_generator_covers_the_language() {
    assert_eq!(gen103::file(7), gen103::file(7));
    let mut seen = std::collections::BTreeSet::new();
    let words = [
        "game ",
        "param ",
        "count:",
        "enum ",
        "token ",
        "card ",
        "counter ",
        "graph ",
        "grid ",
        "zone ",
        "setup",
        "step ",
        "action ",
        "require",
        "cost",
        "effect",
        "trigger ",
        "condition ",
        "final",
        "rank_by",
        "invariant ",
        "goal ",
        "move ",
        "deal ",
        "shuffle ",
        "let ",
        "roll ",
        "if ",
        "else",
        "for ",
        "@assume",
        "///",
        "//",
        " in ",
        " mod ",
        "not ",
        "%",
        "pp",
        "_",
        "\t",
    ];
    let mut parsed = 0;
    for seed in 0..300 {
        let s = gen103::file(seed);
        if rs_dsl::parse(&s).is_ok() {
            parsed += 1;
        }
        for w in words {
            if s.contains(w) {
                seen.insert(w);
            }
        }
    }
    assert_eq!(parsed, 300, "every generated file parses");
    let missing: Vec<_> = words.iter().filter(|w| !seen.contains(*w)).collect();
    assert!(missing.is_empty(), "the generator never writes {missing:?}");
}

// US-103 N-1: the formatter is a pure function: the same tree gives the
// same text on any thread, any number of times.
#[test]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test runs the formatter on several threads"
)]
fn us103_t_same_text_on_every_thread() {
    let asts: Vec<rs_dsl::Program> = (0..64)
        .filter_map(|seed| rs_dsl::parse(&gen103::file(seed)).ok())
        .collect();
    let expected: Vec<String> = asts.iter().map(rs_dsl::format).collect();
    let asts = std::sync::Arc::new(asts);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let asts = std::sync::Arc::clone(&asts);
            std::thread::spawn(move || asts.iter().map(rs_dsl::format).collect::<Vec<_>>())
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().expect("the thread finished"), expected);
    }
}
