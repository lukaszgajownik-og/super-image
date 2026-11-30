//! US-104: static validation (spec section 14) and the presentation of
//! parser errors (US-104 brief, sections 7 and 10).
//!
//! Every code of section 15.2 that v0 can report has a case below, with the
//! place it must mark (`⟦...⟧`), so each class of error has a test in the
//! repo (acceptance criterion 3 of US-104).

use std::sync::LazyLock;

use rs_dsl::{Code, Diagnostic, Span, Stage};

// Files outside the crate are read at run time (see `common`), so the scratch
// workspaces of the US-002 and US-005 tests, which copy only `crates/`, build.
mod common;

static NIM: LazyLock<String> = LazyLock::new(|| common::read("games/nim/nim.rsm"));
static WAR: LazyLock<String> = LazyLock::new(|| common::read("games/war/war.rsm"));
static SPEC: LazyLock<String> = LazyLock::new(|| common::read("docs/dsl-spec.md"));

/// A small valid game without warnings, the base of the cases.
const BASE: &str = r#"dsl 0

game g {
  title: "G"
}

params {
  param limit: int 1 to 10 = 3
}

players {
  count: 2
}

components {
  enum color { red, blue }
  card tile(color: color) { start: bag }
  counter score per player: int 0 to 100 = 0
}

zones {
  zone bag {
    visibility: hidden
    ordered: true
  }
  zone hand per player { visibility: owner }
}

setup {
  shuffle bag
  deal 1 from bag to hand
}

turn {
  order: seats
  step main { choose: draw }
}

actions {
  action draw(times: int 1 to limit) {
    require { count(bag) >= times }
    effect {
      let first = top(bag).color
      move times from bag to hand(actor)
      if first == red {
        score(actor) += 1
      }
    }
  }
}

end {
  condition empty {
    when: count(bag) == 0
    outcome: by_score
  }
}

scoring {
  rank_by: score
}
"#;

/// `BASE` with `old` replaced by `new` (exactly once).
fn edit(src: &str, old: &str, new: &str) -> String {
    assert_eq!(src.matches(old).count(), 1, "`{old}` must occur once");
    src.replacen(old, new, 1)
}

/// Removes the markers `⟦` and `⟧` and returns the text and the span
/// between them.
fn marked(src: &str) -> (String, Span) {
    let mut text = String::new();
    let (mut line, mut col) = (1u32, 1u32);
    let (mut start, mut end) = (None, None);
    for c in src.chars() {
        match c {
            '⟦' => start = Some((line, col)),
            '⟧' => end = Some((line, col)),
            '\n' => {
                text.push(c);
                line += 1;
                col = 1;
            }
            _ => {
                text.push(c);
                col += 1;
            }
        }
    }
    let (Some((l1, c1)), Some((l2, c2))) = (start, end) else {
        panic!("no markers in\n{src}");
    };
    (text, Span::new(l1, c1, l2, c2))
}

fn mutate(src: &str, line: usize, new: &str) -> String {
    src.split('\n')
        .enumerate()
        .map(|(i, l)| if i + 1 == line { new } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

fn codes(report: &rs_dsl::Report) -> Vec<Code> {
    report.diagnostics.iter().map(|d| d.code).collect()
}

fn only(report: &rs_dsl::Report, code: Code) -> &Diagnostic {
    let found: Vec<&Diagnostic> = report
        .diagnostics
        .iter()
        .filter(|d| d.code == code)
        .collect();
    assert_eq!(
        found.len(),
        1,
        "one {code} expected: {:#?}",
        report.diagnostics
    );
    found[0]
}

// US-104 D-6: the base of the cases is valid and has no warning.
#[test]
fn us104_base_is_valid() {
    let r = rs_dsl::check(BASE);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    assert_eq!((r.parse, r.validate), (Stage::Passed, Stage::Passed));
}

// US-104 D-6 T-4: Nim and War pass, with the one warning of their `@assume`.
#[test]
fn us104_corpus_is_valid_with_one_warning() {
    for (src, line, note) in [
        (NIM.as_str(), 61, "it applies to `choose` at line 62"),
        (
            WAR.as_str(),
            77,
            "it applies to the `for` statement at line 78",
        ),
    ] {
        let r = rs_dsl::check(src);
        assert!(r.valid());
        assert_eq!(codes(&r), vec![Code::W2101]);
        let d = only(&r, Code::W2101);
        assert_eq!(d.span.line, line);
        assert_eq!(d.message, "unresolved assumption `A1`");
        assert_eq!(d.label.as_deref(), Some("not confirmed yet"));
        assert_eq!(d.notes(), vec![note.to_owned()]);
        assert_eq!(
            d.help.as_deref(),
            Some("delete this line to confirm it, or change the rule below it")
        );
        assert_eq!(r.dsl, Some(0));
        assert_eq!(r.counts.as_ref().map(|c| c.assumptions), Some(1));
    }
}

/// (code, source with the marked place).
fn cases() -> Vec<(Code, String)> {
    let b = BASE;
    vec![
        (
            Code::E2001,
            edit(
                b,
                "turn {\n  order: seats\n  step main { choose: draw }\n}\n\nactions",
                "⟦actions⟧",
            ),
        ),
        (
            Code::E2002,
            edit(b, "when: count(bag) == 0", "when: count(bag) == ⟦zero⟧"),
        ),
        (
            Code::E2003,
            edit(b, "move times from bag to", "move times from ⟦bga⟧ to"),
        ),
        (Code::E2004, edit(b, "choose: draw }", "choose: ⟦drwa⟧ }")),
        (
            Code::E2005,
            edit(
                b,
                "action draw(times: int 1 to limit)",
                "action draw(times: ⟦amount⟧)",
            ),
        ),
        (
            Code::E2006,
            edit(
                b,
                "  zone hand per",
                "  zone ⟦bag⟧ { visibility: public }\n  zone hand per",
            ),
        ),
        (
            Code::E2007,
            edit(
                b,
                "action draw(times: int 1 to limit)",
                "action draw(⟦bag⟧: int 1 to limit)",
            ),
        ),
        (
            Code::E2008,
            edit(b, "when: count(bag) == 0", "when: ⟦count(bag)⟧"),
        ),
        (
            Code::E2009,
            edit(b, "move times from bag to", "move times from ⟦bag(1)⟧ to"),
        ),
        (
            Code::E2010,
            edit(
                b,
                "let first = top(bag).color",
                "let first = ⟦top(bag).colour⟧",
            ),
        ),
        (
            Code::E2011,
            edit(
                b,
                "    visibility: hidden\n    ordered",
                "    visibility: ⟦owner⟧\n    ordered",
            ),
        ),
        (
            Code::E2012,
            format!("{b}\ninvariants {{\n  invariant i: seat(⟦actor⟧) == 1\n}}\n"),
        ),
        (
            Code::E2013,
            edit(b, "int 0 to 100 = 0", "int 0 to ⟦turns⟧ = 0"),
        ),
        (
            Code::E2014,
            edit(b, "int 1 to 10 = 3", "int 1 to 10 = ⟦30⟧"),
        ),
        (
            Code::E2015,
            edit(
                b,
                "      move times from bag to hand(actor)\n",
                "      move times from bag to hand(actor)\n      move 1 from ⟦hand(actor)⟧ to bag\n",
            ),
        ),
        (
            Code::E2016,
            edit(
                b,
                "      move times from bag to hand(actor)\n",
                "      move times from bag to hand(actor)\n      ⟦shuffle hand(actor)⟧\n",
            ),
        ),
        (
            Code::E2017,
            edit(
                b,
                "  zone hand per",
                "  zone ⟦discard⟧ { visibility: public }\n  zone hand per",
            ),
        ),
        (
            Code::E2018,
            edit(
                b,
                "  }\n}\n\nend {",
                "  }\n\n  action ⟦pass⟧ {\n    effect {\n      score(actor) += 0\n    }\n  }\n}\n\nend {",
            ),
        ),
        (
            Code::E2019,
            edit(
                b,
                "end {\n  condition empty {\n    when: count(bag) == 0\n    outcome: by_score\n  }\n}",
                "⟦end⟧ {\n}",
            ),
        ),
        (
            Code::E2020,
            edit(b, "        score(actor) += 1", "        ⟦limit⟧ = 1"),
        ),
        (
            Code::E2021,
            edit(
                b,
                "    require { count(bag) >= times }\n",
                "    require { count(bag) >= times }\n    cost {\n      ⟦shuffle⟧ bag\n    }\n",
            ),
        ),
        (
            Code::E2022,
            edit(b, "deal 1 from bag to hand", "deal 1 from bag to ⟦bag⟧"),
        ),
        (Code::E2023, edit(b, "{ start: bag }", "{ start: ⟦hand⟧ }")),
        (
            Code::E2024,
            edit(b, "choose: draw }", "choose: draw, ⟦draw⟧ }"),
        ),
        (Code::E2025, edit(b, "rank_by: score", "rank_by: ⟦limit⟧")),
        (
            Code::E2026,
            edit(
                b,
                "    outcome: by_score\n  }\n}\n\nscoring {\n  rank_by: score\n}\n",
                "    outcome: ⟦by_score⟧\n  }\n}\n",
            ),
        ),
        (
            Code::E2027,
            edit(b, "counter score per player", "counter score per ⟦limit⟧"),
        ),
        (
            Code::E2028,
            edit(
                b,
                "action draw(times: int 1 to limit)",
                "action ⟦draw⟧(times: int 1 to limit, more: int 1 to 100_000)",
            ),
        ),
        (Code::E2029, edit(b, "count: 2", "count: ⟦0⟧")),
        (
            Code::E2030,
            edit(
                b,
                "  step main",
                "  @assume A1 \"x\"\n  ⟦@assume A1⟧ \"y\"\n  step main",
            ),
        ),
        (
            Code::E2031,
            edit(
                b,
                "\nzones {",
                "\nboard {\n  graph map {\n    node city { north, south }\n    edge road {\n      ⟦north_north⟧: north, north\n    }\n  }\n}\n\nzones {",
            ),
        ),
        (
            Code::E2032,
            edit(
                b,
                "\nzones {",
                "\nboard {\n  grid field {\n    cell square\n    width: ⟦0⟧\n    height: 1\n  }\n}\n\nzones {",
            ),
        ),
        (
            Code::E2033,
            edit(
                b,
                "card tile(color: color)",
                "card ⟦tile⟧(color: color, n: int 1 to 600_000)",
            ),
        ),
        (
            Code::E2034,
            edit(
                b,
                "card tile(color: color) { start: bag }",
                "card tile(color: color) {\n    copies: ⟦limit - 5⟧\n    start: bag\n  }",
            ),
        ),
        (
            Code::E2038,
            edit(
                b,
                "\nend {",
                "\ntriggers {\n  trigger refill {\n    on: emptied(⟦hand(actor)⟧)\n    effect {\n      shuffle bag\n    }\n  }\n}\n\nend {",
            ),
        ),
        (
            Code::E2039,
            edit(
                b,
                "      move times from bag to hand(actor)\n",
                "      move times from bag to hand(actor)\n      deal all from ⟦hand(actor)⟧ to hand\n",
            ),
        ),
        (
            Code::W2101,
            edit(b, "  step main", "  ⟦@assume A1⟧ \"x\"\n  step main"),
        ),
        (
            Code::W2102,
            edit(
                b,
                "  param limit",
                "  param ⟦spare⟧: bool = false\n  param limit",
            ),
        ),
        (
            Code::W2103,
            edit(
                b,
                "require { count(bag) >= times }",
                "require { ⟦limit > 10⟧ }",
            ),
        ),
    ]
}

// US-104 D-6 D-7: every class of error and warning is detected, at the
// right place, with a message, a label and a help line.
#[test]
fn us104_every_check_has_a_case() {
    let mut failures = Vec::new();
    for (code, src) in cases() {
        let (text, span) = marked(&src);
        let r = rs_dsl::check(&text);
        let hit = r
            .diagnostics
            .iter()
            .find(|d| d.code == code && d.span == span);
        match hit {
            None => failures.push(format!(
                "{code} at {span:?} expected, got {:?}\n{text}",
                r.diagnostics
                    .iter()
                    .map(|d| (d.code, d.span, d.message.clone()))
                    .collect::<Vec<_>>()
            )),
            Some(d) => {
                if d.message.is_empty()
                    || d.message.ends_with('.')
                    || d.message.starts_with(|c: char| c.is_uppercase())
                {
                    failures.push(format!("{code}: message `{}` breaks section 15", d.message));
                }
                if d.help.as_deref().is_none_or(str::is_empty) {
                    failures.push(format!("{code}: no help"));
                }
                if d.label.as_deref().is_none_or(str::is_empty) {
                    failures.push(format!("{code}: no label"));
                }
                let is_warning = code.as_str().starts_with('W');
                if r.valid() == !is_warning && !is_warning {
                    failures.push(format!("{code}: the file is still valid"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// US-104 D-7: the cases cover every validation code of the crate except the
// overrides of US-105.
#[test]
fn us104_cases_cover_every_validation_code() {
    let covered: Vec<Code> = cases().into_iter().map(|(c, _)| c).collect();
    for code in Code::VALIDATION {
        if matches!(code, Code::E2035 | Code::E2036 | Code::E2037) {
            continue;
        }
        assert!(covered.contains(&code), "no case for {code}");
    }
}

/// The rows of the table in section 15.2: (code, meaning).
fn spec_table() -> Vec<(String, String)> {
    let start = SPEC.find("### 15.2 ").expect("section 15.2");
    let end = SPEC[start..]
        .find("### 15.3 ")
        .map_or(SPEC.len(), |e| start + e);
    SPEC[start..end]
        .lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.split(" | ").collect();
            let code = cells.first()?.strip_prefix("| `")?.strip_suffix('`')?;
            Some((code.to_owned(), cells.get(1)?.replace("\\|", "|")))
        })
        .collect()
}

// US-104 D-7: the validation codes are rows of section 15.2 with the same
// meaning; the rows the crate does not know yet belong to US-208.
#[test]
fn us104_codes_are_rows_of_section_15_2() {
    let table = spec_table();
    for code in Code::VALIDATION {
        let row = table.iter().find(|(c, _)| c == code.as_str());
        assert_eq!(
            row.map(|(_, m)| m.as_str()),
            Some(code.meaning()),
            "{code} in section 15.2"
        );
    }
    for (code, _) in &table {
        let known = Code::VALIDATION.iter().any(|c| c.as_str() == code);
        let us208 = [
            "E2040", "E2041", "E2042", "E2043", "E2044", "E2045", "E2046", "E2047",
        ];
        // Instance limits checked by the engine in `new_game` (US-106).
        let engine = ["E2048", "E2049"];
        assert!(
            known || us208.contains(&code.as_str()) || engine.contains(&code.as_str()),
            "{code} is not in the crate"
        );
    }
}

// US-104: a fix for `E2024` removes the second name with its comma.
#[test]
fn us104_duplicate_choose_has_a_suggestion() {
    let src = edit(BASE, "choose: draw }", "choose: draw, draw }");
    let r = rs_dsl::check(&src);
    let d = only(&r, Code::E2024);
    let s = d.suggestion().expect("suggestion");
    assert_eq!(s.replacement, "");
    assert_eq!(s.span, Span::new(d.span.line, 27, d.span.line, 33));
}

// US-104: unresolved names switch off the whole-file analyses (no cascade).
#[test]
fn us104_no_cascade_after_unknown_names() {
    let src = edit(
        BASE,
        "move times from bag to hand(actor)",
        "move times from bag to hnd(actor)",
    );
    let r = rs_dsl::check(&src);
    assert_eq!(codes(&r), vec![Code::E2003]);
    let src = mutate(&WAR, 34, "  zone piles per player {");
    let r = rs_dsl::check(&src);
    assert_eq!(codes(&r), vec![Code::E2003, Code::W2101]);
}

// US-104: the creation checks run for every player count, with a note.
#[test]
fn us104_instance_checks_name_the_player_count() {
    let src = edit(BASE, "count: 2", "count: 2 to 4");
    let src = edit(
        &src,
        "action draw(times: int 1 to limit)",
        "action draw(times: int 1 to 20_000, p: player)",
    );
    let r = rs_dsl::check(&src);
    let d = only(&r, Code::E2028);
    assert_eq!(
        d.message,
        "action `draw` has 80_000 parameter combinations, at most 65_536"
    );
    assert_eq!(
        d.notes(),
        vec!["with default params and 4 players".to_owned()]
    );
    let src = edit(
        BASE,
        "card tile(color: color)",
        "card tile(color: color, n: int 1 to 1_000_000)",
    );
    let r = rs_dsl::check(&src);
    assert_eq!(
        only(&r, Code::E2033).message,
        "2_000_000 components, at most 1_048_576"
    );
    let src = edit(
        BASE,
        "{ start: bag }",
        "{\n    copies: limit - 5\n    start: bag\n  }",
    );
    let r = rs_dsl::check(&src);
    assert_eq!(
        only(&r, Code::E2034).message,
        "negative `copies` for `tile`: -2"
    );
}

// US-104 US-106: validation works on an AST without spans (read from
// JSON) and reports the same codes.
#[test]
fn us104_validates_an_ast_without_source() {
    let src = edit(BASE, "when: count(bag) == 0", "when: count(bag)");
    let program = rs_dsl::parse(&src).expect("parses");
    let json = serde_json::to_string(&program).expect("json");
    let mut value: serde_json::Value = serde_json::from_str(&json).expect("value");
    strip_spans(&mut value);
    let read: rs_dsl::Program = serde_json::from_value(value).expect("AST from JSON");
    let ds = rs_dsl::validate(&read, None);
    assert_eq!(
        ds.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::E2008]
    );
    assert!(ds.iter().all(|d| d.span.is_unknown()));
}

fn strip_spans(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            map.remove("span");
            map.values_mut().for_each(strip_spans);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_spans),
        _ => {}
    }
}

// US-104: the examples of the brief (section 10), as data. The CLI tests
// check the rendered text.
#[test]
fn us104_brief_examples() {
    // Example 3.
    let r = rs_dsl::check(&mutate(
        &NIM,
        69,
        "    require { count(heap(which)) = amount }",
    ));
    assert_eq!((r.parse, r.validate), (Stage::Failed, Stage::Skipped));
    assert_eq!(r.game.as_deref(), Some("nim"));
    assert!(r.counts.is_none());
    let d = only(&r, Code::E1012);
    assert_eq!(d.span, Span::new(69, 34, 69, 35));
    assert_eq!(d.suggestion().map(|s| s.replacement.as_str()), Some("=="));
    // Example 5.
    let src = mutate(&NIM, 44, "  zone heap per heap_name { visibility: owner }");
    let src = mutate(&src, 62, "    choose: take, take");
    let src = mutate(&src, 79, "    when: count(taken)");
    let r = rs_dsl::check(&src);
    assert_eq!(
        codes(&r),
        vec![Code::E2011, Code::E2024, Code::E2008, Code::W2101]
    );
    let d = only(&r, Code::E2024);
    let s = d.suggestion().expect("suggestion");
    assert_eq!(
        (s.span, s.replacement.as_str()),
        (Span::new(62, 17, 62, 23), "")
    );
    assert_eq!(
        only(&r, Code::E2008).help.as_deref(),
        Some("compare the number, for example `count(taken) > 0`")
    );
    // Example 7.
    let r = rs_dsl::check(&mutate(&WAR, 43, "    ordered: false"));
    let d = only(&r, Code::E2016);
    assert_eq!(d.span, Span::new(66, 18, 66, 36));
    assert_eq!(d.related(), vec![Span::new(67, 20, 67, 44)]);
    assert_eq!(
        d.notes(),
        vec![
            "also at line 67".to_owned(),
            "only an ordered zone has a top and a bottom".to_owned()
        ]
    );
    assert_eq!(
        d.help.as_deref(),
        Some("change `ordered: false` to `ordered: true` in zone `battle` (line 43)")
    );
    // Example 8.
    let r = rs_dsl::check(&mutate(&WAR, 1, "dsl 1"));
    assert_eq!((r.dsl, r.game.as_deref()), (Some(1), None));
    assert_eq!(codes(&r), vec![Code::E1001]);
    // Example 9.
    let r = rs_dsl::check(NIM.trim_end().strip_suffix('}').expect("brace"));
    let d = only(&r, Code::E1010);
    assert_eq!(d.span, Span::point(95, 51));
    assert_eq!(d.notes(), vec!["`goals` opens at line 89".to_owned()]);
    // Example 10: Windows-1250.
    let mut bytes = mutate(&WAR, 19, "  // Kolory nie maXX znaczenia w Wojnie.").into_bytes();
    let at = bytes.windows(2).position(|w| w == b"XX").expect("XX");
    bytes.splice(at..at + 2, [0xB9u8]);
    let r = rs_dsl::check_bytes(&bytes);
    let d = only(&r, Code::E1003);
    assert_eq!(d.span, Span::new(19, 19, 19, 20));
    assert_eq!(d.label.as_deref(), Some("byte 0xB9 is not UTF-8"));
    assert_eq!(r.dsl, Some(0));
    // Example 13.
    let r = rs_dsl::check(&mutate(&WAR, 34, "  zone piles per player {"));
    let d = only(&r, Code::E2003);
    assert_eq!(d.span, Span::new(49, 24, 49, 28));
    assert_eq!(
        d.notes(),
        vec!["also used at lines 64, 70, 74, 79, 89 and 102".to_owned()]
    );
    assert_eq!(d.related().len(), 6);
    // Example 14.
    let r = rs_dsl::check(&mutate(&NIM, 7, "  title: \"Nim – wersja Ździsława\";"));
    assert_eq!(only(&r, Code::E1014).span, Span::new(7, 34, 7, 35));
    let r = rs_dsl::check(&mutate(&WAR, 95, "\t\twhen: turns >= max_turn"));
    assert_eq!(codes(&r), vec![Code::E2002, Code::W2101]);
    assert_eq!(only(&r, Code::E2002).span, Span::new(95, 18, 95, 26));
    // Examples 15 and 16.
    let r = rs_dsl::check("Nim for two players. Take 1 to 3 stones.\n");
    assert_eq!(only(&r, Code::E1002).span, Span::new(1, 1, 1, 4));
    let r = rs_dsl::check("");
    let d = only(&r, Code::E1002);
    assert_eq!(d.notes(), vec!["the file is empty".to_owned()]);
    assert_eq!(
        d.suggestion().map(|s| s.replacement.as_str()),
        Some("dsl 0\n")
    );
}

// US-104 N-8: the dsl version as written, for `result.dsl`.
#[test]
fn us104_dsl_version_as_written() {
    for (header, dsl) in [("dsl 01", Some(1)), ("dsl 0.1", None), ("dsl x", None)] {
        let r = rs_dsl::check(&mutate(&NIM, 1, header));
        assert_eq!(r.dsl, dsl, "{header}");
        assert_eq!(r.parse, Stage::Failed);
    }
}

// US-104 fix round (F): without `turn` the actions are not reported one by
// one as never offered; the missing section says it.
#[test]
fn us104_no_e2018_without_turn() {
    let src = edit(
        BASE,
        "turn {\n  order: seats\n  step main { choose: draw }\n}\n\n",
        "",
    );
    let r = rs_dsl::check(&src);
    assert_eq!(codes(&r), vec![Code::E2001]);
}

// US-104 fix round (G, I): the trigger's own key must have the zone's key
// type; a zone in a constant position is not a constant.
#[test]
fn us104_emptied_key_type_and_zone_constant() {
    let src = edit(
        BASE,
        "\nend {",
        "\ntriggers {\n  trigger refill per color {\n    on: emptied(hand(color))\n    effect {\n      shuffle bag\n    }\n  }\n}\n\nend {",
    );
    let r = rs_dsl::check(&src);
    assert_eq!(codes(&r), vec![Code::E2008], "{:#?}", r.diagnostics);
    let src = edit(
        BASE,
        "card tile(color: color) { start: bag }",
        "card tile(color: color) {\n    copies: bag\n    start: bag\n  }",
    );
    let r = rs_dsl::check(&src);
    assert_eq!(codes(&r), vec![Code::E2013], "{:#?}", r.diagnostics);
}

// US-104 fix round (K): repeats on the line of the first diagnostic are not
// named again in `also at line N`.
#[test]
fn us104_also_at_names_other_lines_only() {
    let src = mutate(&WAR, 43, "    ordered: false");
    let src = mutate(
        &src,
        66,
        "      let mine = top(battle(actor)).rank + top(battle(actor)).rank",
    );
    let r = rs_dsl::check(&src);
    let d = only(&r, Code::E2016);
    assert_eq!(d.related().len(), 2);
    assert_eq!(
        d.notes().first().map(String::as_str),
        Some("also at line 67")
    );
}

// US-104 fix round (C): constructs of US-207 are `E1042`, not a syntax
// error, with the section of the spec.
#[test]
fn us104_us207_constructs_are_not_supported_yet() {
    let sketch = common::read("games/rail-sketch/rail_sketch.rsm");
    let r = rs_dsl::check(&sketch);
    let d = only(&r, Code::E1042);
    assert_eq!(
        d.message,
        "`table` is not supported by this version of rulesmith yet"
    );
    assert_eq!(
        d.notes(),
        ["part of DSL 0 (spec section 7.4), support is planned".to_owned()]
    );
    assert_eq!(
        d.help.as_deref(),
        Some("rewrite this part without `table`, or use a newer rulesmith")
    );
    for (line, text) in [
        (61, "    when: turns >= 0"),
        (71, "      move amount stone from heap(which) to taken"),
        (71, "      move top(heap(which)) to taken"),
        (71, "      do refill"),
        (
            79,
            "    when: all(count(heap(h)) == 0 for h in heap_name if true)",
        ),
    ] {
        let r = rs_dsl::check(&mutate(&NIM, line, text));
        assert_eq!(codes(&r), vec![Code::E1042], "{text}");
    }
    // A keyword used as a name stays E1018.
    let r = rs_dsl::check(&mutate(
        &NIM,
        47,
        "  zone procedures { visibility: public }",
    ));
    assert_eq!(codes(&r), vec![Code::E1018]);
}

// US-104 fix round (L): a binary file says so; a long operator chain gets
// a help that fits it.
#[test]
fn us104_binary_file_and_operator_chain() {
    let r = rs_dsl::check_bytes(b"\x00\x01\x02");
    assert!(
        r.diagnostics[0]
            .notes()
            .contains(&"the file looks binary, not a rules file".to_owned()),
        "{:#?}",
        r.diagnostics
    );
    let chain = vec!["1"; 30].join(" + ");
    let r = rs_dsl::check(&mutate(&NIM, 85, &format!("  invariant i: {chain} == 0")));
    let d = only(&r, Code::E1038);
    assert_eq!(
        d.help.as_deref(),
        Some("split the expression with `let`, or use `sum(...)`")
    );
}

mod no_panic {
    use proptest::prelude::*;

    use super::{NIM, WAR};

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        // US-104 N-8: `check` never panics on arbitrary bytes.
        #[test]
        fn us104_check_never_panics_on_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
            let _ = rs_dsl::check_bytes(&bytes);
        }

        // US-104 N-8: nor on the corpus with a line removed, duplicated or
        // with one character replaced, which reaches the validator.
        #[test]
        fn us104_check_never_panics_on_mutated_corpus(
            war in any::<bool>(),
            line in 0usize..110,
            op in 0u8..3,
            at in 0usize..60,
            c in prop::sample::select(vec!['a', '_', '(', ')', '1', ' ', 'z', ':', '}']),
        ) {
            let src = if war { WAR.as_str() } else { NIM.as_str() };
            let mut lines: Vec<String> = src.split('\n').map(str::to_owned).collect();
            let index = line % lines.len();
            match op {
                0 => { lines.remove(index); }
                1 => { let l = lines[index].clone(); lines.insert(index, l); }
                _ => {
                    let mut chars: Vec<char> = lines[index].chars().collect();
                    if !chars.is_empty() {
                        let i = at % chars.len();
                        chars[i] = c;
                    }
                    lines[index] = chars.into_iter().collect();
                }
            }
            let _ = rs_dsl::check(&lines.join("\n"));
        }
    }
}
