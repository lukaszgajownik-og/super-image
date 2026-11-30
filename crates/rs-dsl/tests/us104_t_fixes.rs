//! US-104 D-7 T-3 N-8 (tester): the `suggestion` of a diagnostic, applied
//! as the brief says (docs/ux/US-104.md, section 8: line and column from 1,
//! columns in Unicode scalar values, end exclusive, an empty range inserts,
//! an empty replacement deletes), removes that diagnostic; and `check`
//! never panics and keeps its invariants on mutated files.

use proptest::prelude::*;
use rs_dsl::{Diagnostic, Report, Severity, Span};

// The examples are read at run time through tester_common, not with
// include_str!: the scratch workspaces of the US-002 and US-005 tests copy
// only crates/.
mod tester_common;

use tester_common::{nim, war};

fn code(d: &Diagnostic) -> String {
    format!("{:?}", d.code)
}

/// Char offset of `line:column` (both from 1) in `text`, or None.
fn offset(text: &[char], line: u32, column: u32) -> Option<usize> {
    let mut l = 1u32;
    let mut start = 0usize;
    if line > 1 {
        for (i, c) in text.iter().enumerate() {
            if *c == '\n' {
                l += 1;
                if l == line {
                    start = i + 1;
                    break;
                }
            }
        }
        if l != line {
            return None;
        }
    }
    let off = start + column as usize - 1;
    (off <= text.len()).then_some(off)
}

fn apply(src: &str, span: Span, replacement: &str) -> Option<String> {
    let chars: Vec<char> = src.chars().collect();
    let a = offset(&chars, span.line, span.column)?;
    let b = offset(&chars, span.end_line, span.end_column)?;
    if a > b {
        return None;
    }
    let mut out: String = chars[..a].iter().collect();
    out.push_str(replacement);
    out.extend(&chars[b..]);
    Some(out)
}

fn dump(r: &Report) -> String {
    r.diagnostics
        .iter()
        .map(|d| {
            format!(
                "{} {:?} {:?} {:?}",
                code(d),
                d.span,
                d.message,
                d.suggestion()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first diagnostic with a suggestion, applied; then the same diagnostic
/// (code and place) must be gone. Returns the fixed text.
fn fix_first(src: &str) -> Result<String, String> {
    let r = rs_dsl::check(src);
    let Some(d) = r.diagnostics.iter().find(|d| d.suggestion().is_some()) else {
        return Err(format!("no suggestion:\n{}", dump(&r)));
    };
    let s = d.suggestion().expect("checked");
    let fixed = apply(src, s.span, &s.replacement).ok_or("suggestion outside the file")?;
    let again = rs_dsl::check(&fixed);
    if again
        .diagnostics
        .iter()
        .any(|x| x.code == d.code && x.span.line == d.span.line)
    {
        return Err(format!(
            "{} {:?} still there after applying {:?}:\nbefore:\n{}\nafter:\n{}",
            code(d),
            d.span,
            s,
            dump(&r),
            dump(&again)
        ));
    }
    Ok(fixed)
}

fn replace_line(text: &str, n: usize, new: &str) -> String {
    text.split('\n')
        .enumerate()
        .map(|(i, l)| if i + 1 == n { new } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The brief (section 7, column `suggestion`) says these errors carry a
/// certain fix. Each is a mutation of Nim or War.
fn with_suggestion() -> Vec<(&'static str, String)> {
    vec![
        ("E1012 (example 3)", replace_line(nim(), 69, "    require { count(heap(which)) = amount }")),
        ("E1013 &&", replace_line(nim(), 69, "    require { count(heap(which)) >= amount && amount > 0 }")),
        ("E1013 ||", replace_line(nim(), 69, "    require { (count(heap(which)) >= amount || amount > 0) }")),
        ("E1014 (example 14A)", replace_line(nim(), 7, "  title: \"Nim \u{2013} wersja \u{179a}dzis\u{142}awa\";")),
        ("E1015 elif (example 6)", replace_line(war(), 72, "      } elif theirs > mine {")),
        ("E1015 else on a new line", war().replace("        }\n      } else {\n        @assume", "        }\n      }\n      else {\n        @assume")),
        ("E1011 brace on the next line", war().replace("      } else {\n        @assume", "      } else\n      {\n        @assume")),
        ("E1020 ..", replace_line(nim(), 12, "  param left_size: int 1..20 = 3")),
        ("E1020 ..=", replace_line(nim(), 12, "  param left_size: int 1..=20 = 3")),
        ("E1021 % as remainder", replace_line(nim(), 69, "    require { count(heap(which)) % 2 == 0 }")),
        ("E1034 flip()", replace_line(war(), 61, "  action flip() {")),
        ("E1009 new snake_case name", replace_line(nim(), 21, "  param maxTakeCount: int 1 to 20 = 3")),
        ("E1010 missing `}` at the end (example 9)", nim().trim_end().strip_suffix('}').unwrap_or(nim()).to_owned()),
        ("E1010 missing `:` after a property", replace_line(nim(), 41, "  zone supply { visibility public }")),
        // Orchestrator, US-104 fix round (UX example): a missing `)` gets the
        // fix only when no operator stands between the open `(` and the
        // token found; `count(heap(which) >= amount }` gets none (see
        // `missing_paren_after_an_operator_gets_no_fix`).
        ("E1010 missing `)`", replace_line(war(), 102, "  invariant cards_in_piles: sum(count(pile(p)) for p in players == 52")),
        ("E1002 empty file (example 16)", String::new()),
        ("E1002 no header", nim().replacen("dsl 0\n\n/// Nim, normal play. Stones lie in three heaps. On your turn, take\n/// one or more stones from a single heap. Whoever takes the last\n/// stone wins.\n", "", 1)),
        ("E2024 (example 5)", replace_line(nim(), 62, "    choose: take, take")),
    ]
}

// US-104 D-7 T-3: every certain fix of the brief exists and works.
#[test]
fn each_suggestion_of_the_brief_exists_and_removes_its_error() {
    let mut failures = Vec::new();
    for (id, src) in with_suggestion() {
        if let Err(e) = fix_first(&src) {
            failures.push(format!("{id}: {e}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// Brief section 8: "Pętla T-3 zawsze kończy się ponownym check" - applying
// the fixes until none is left ends with a file without the fixed errors.
// Several fixes of one run are applied from the last to the first.
#[test]
fn applying_all_fixes_from_last_to_first_converges() {
    let src = replace_line(
        &replace_line(
            &replace_line(nim(), 7, "  title: \"Nim\";"),
            62,
            "    choose: take, take",
        ),
        69,
        "    require { count(heap(which)) >= amount && amount > 0 }",
    );
    let mut text = src;
    for _ in 0..10 {
        let r = rs_dsl::check(&text);
        let mut sugg: Vec<_> = r
            .diagnostics
            .iter()
            .filter_map(|d| d.suggestion().cloned())
            .collect();
        if sugg.is_empty() {
            break;
        }
        sugg.sort_by_key(|s| (s.span.line, s.span.column));
        for s in sugg.iter().rev() {
            text = apply(&text, s.span, &s.replacement).expect("inside the file");
        }
    }
    let r = rs_dsl::check(&text);
    assert!(r.valid(), "{}", dump(&r));
}

// Brief section 7 (E1010: a fix only when exactly one punctuation is
// expected) and example 9 (`\n}` only when exactly one block is open at the
// end of the file): a file that ends inside parentheses must not get the
// `\n}` fix, or the fix it gets must remove the error. Reported by the
// reviewer too.
#[test]
fn end_of_file_inside_parentheses_gets_no_wrong_fix() {
    let lines: Vec<&str> = nim().trim_end().split('\n').collect();
    for (keep, last) in [
        (94, "  goal first_player_wins: win_rate(seat: 1"),
        (
            85,
            "  invariant supply_empty_after_setup: (count(supply) == 0",
        ),
    ] {
        let src = lines[..keep].join("\n") + "\n" + last + "\n";
        let r = rs_dsl::check(&src);
        let d = r.diagnostics.first().expect("an error");
        assert_eq!(code(d), "E1010", "{}", dump(&r));
        if let Some(s) = d.suggestion() {
            // The end of the file moves with the inserted text, so the
            // E1010 must be gone from the whole file, not only from its line.
            let fixed = apply(&src, s.span, &s.replacement).expect("inside the file");
            let again = rs_dsl::check(&fixed);
            assert!(
                again.diagnostics.iter().all(|x| code(x) != "E1010"),
                "{last:?}: fix {s:?} leaves\n{}",
                dump(&again)
            );
        }
    }
}

// Orchestrator, US-104 fix round (UX and reviewer): the `)` of
// `count(heap(which) >= amount }` may belong before `>=` or before `}`, so
// the fix is not certain and there is none; a property key without its
// `:` gets the certain insertion.
#[test]
fn missing_paren_after_an_operator_gets_no_fix() {
    let src = replace_line(nim(), 69, "    require { count(heap(which) >= amount }");
    let r = rs_dsl::check(&src);
    assert_eq!(r.diagnostics.first().map(code).as_deref(), Some("E1010"));
    assert!(
        r.diagnostics.iter().all(|d| d.suggestion().is_none()),
        "{}",
        dump(&r)
    );
    let src = replace_line(nim(), 41, "  zone supply { visibility public }");
    let fixed = fix_first(&src).unwrap_or_else(|e| panic!("{e}"));
    assert!(fixed.contains("visibility: public"), "{fixed}");
}

// Found by the property test below: `elif` that does not follow `}` gets
// the fix `else if`, which leaves an E1015 (`else` must follow `}`) on the
// same line. A suggestion must be certain (brief section 7).
#[test]
fn elif_not_after_a_brace_gets_no_wrong_fix() {
    let src = replace_line(war(), 63, "elif      for p in players {");
    let r = rs_dsl::check(&src);
    assert_eq!(
        r.diagnostics.first().map(code).as_deref(),
        Some("E1015"),
        "{}",
        dump(&r)
    );
    if r.diagnostics.iter().any(|d| d.suggestion().is_some()) {
        fix_first(&src).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Certain fixes only (brief section 7): none for "did you mean", E1001,
/// E1027, W2101.
#[test]
fn guesses_carry_no_suggestion() {
    for src in [
        replace_line(nim(), 71, "      move amount from heap(which) to taknen"),
        replace_line(war(), 95, "    when: turns >= max_turn"),
        replace_line(war(), 1, "dsl 1"),
        replace_line(nim(), 41, "  zone supply { ordered: true }"),
        nim().to_owned(),
    ] {
        let r = rs_dsl::check(&src);
        assert!(!r.diagnostics.is_empty());
        assert!(
            r.diagnostics.iter().all(|d| d.suggestion().is_none()),
            "{}",
            dump(&r)
        );
    }
}

fn lines_of(game: bool) -> Vec<&'static str> {
    (if game { nim() } else { war() }).split('\n').collect()
}

const VOCAB: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    ",",
    ":",
    "=",
    "==",
    "&&",
    ";",
    "..",
    "%",
    "elif",
    "x",
    "1",
    "-1",
    "0",
    "taken",
    "heap",
    "pile",
    "box",
    "actor",
    "player",
    "players",
    "count",
    "top",
    "move",
    "all",
    "per",
    "true",
    "\"s\"",
    "@assume A1 \"t\"",
    "/// d",
    "9_007_199_254_740_991",
    "\u{e9}",
    "\t",
];

fn mutated(game: bool, op: u8, i: usize, j: usize, w: usize) -> String {
    let mut lines: Vec<String> = lines_of(game).into_iter().map(str::to_owned).collect();
    let n = lines.len();
    let (i, j) = (i % n, j % n);
    match op % 5 {
        0 => {
            lines.remove(i);
        }
        1 => {
            let l = lines[i].clone();
            lines.insert(j, l);
        }
        2 => lines.swap(i, j),
        3 => {
            // Replace the w-th word of line i by a word of VOCAB.
            let words: Vec<&str> = lines[i].split(' ').collect();
            if !words.is_empty() {
                let k = w % words.len();
                let mut ws: Vec<String> = words.iter().map(|s| (*s).to_owned()).collect();
                ws[k] = VOCAB[j % VOCAB.len()].to_owned();
                lines[i] = ws.join(" ");
            }
        }
        _ => {
            let l = lines[j].clone();
            lines[i].push_str(&l);
        }
    }
    lines.join("\n")
}

fn invariants(src: &str, r: &Report) -> Result<(), String> {
    let n_lines = src.split('\n').count() as u32;
    let mut seen_warning = false;
    let mut last: Option<(u32, u32)> = None;
    for d in &r.diagnostics {
        let s = d.span;
        if s.is_unknown()
            || s.line == 0
            || s.column == 0
            || s.line > n_lines + 1
            || (s.end_line, s.end_column) < (s.line, s.column)
        {
            return Err(format!("bad span {s:?} for {}", code(d)));
        }
        if d.help.as_ref().is_none_or(String::is_empty) {
            return Err(format!("{} has no help", code(d)));
        }
        let warning = d.severity() == Severity::Warning;
        if seen_warning && !warning {
            return Err("an error after a warning".into());
        }
        if warning && !seen_warning {
            last = None;
        }
        seen_warning |= warning;
        if let Some(p) = last
            && p > (s.line, s.column)
        {
            return Err(format!("not sorted at {s:?}"));
        }
        last = Some((s.line, s.column));
        // T-3: a certain fix removes its diagnostic.
        if let Some(sg) = d.suggestion() {
            let fixed =
                apply(src, sg.span, &sg.replacement).ok_or("suggestion outside the file")?;
            let again = rs_dsl::check(&fixed);
            if again
                .diagnostics
                .iter()
                .any(|x| x.code == d.code && x.span == d.span)
            {
                return Err(format!(
                    "{} at {:?} stays after its fix {:?}",
                    code(d),
                    d.span,
                    sg
                ));
            }
        }
    }
    if r.errors() > rs_dsl::MAX_ERRORS {
        return Err("more than MAX_ERRORS".into());
    }
    if r.valid() != (r.errors() == 0) {
        return Err("valid() disagrees with errors()".into());
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 768, ..ProptestConfig::default() })]

    // N-8 D-7 T-3: no panic, sound spans, order, help on every diagnostic,
    // and every suggestion removes its diagnostic.
    #[test]
    fn check_keeps_its_invariants_on_mutated_examples(game in any::<bool>(), op in any::<u8>(), i in 0usize..200, j in 0usize..200, w in 0usize..20) {
        let src = mutated(game, op, i, j, w);
        let r = rs_dsl::check(&src);
        if let Err(e) = invariants(&src, &r) {
            prop_assert!(false, "{e}\n--- file ---\n{src}\n--- report ---\n{}", dump(&r));
        }
    }

    // N-8: arbitrary bytes never panic.
    #[test]
    fn check_bytes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let r = rs_dsl::check_bytes(&bytes);
        prop_assert!(r.errors() <= rs_dsl::MAX_ERRORS);
    }
}
