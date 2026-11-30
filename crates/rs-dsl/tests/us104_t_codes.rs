//! US-104 D-6 D-7 N-8 (tester): every validation code of spec section 15.2
//! for the v0 constructs, through the public API (`rs_dsl::check`,
//! `rs_dsl::validate`, `rs_dsl::arrange`), black box.
//!
//! For each code there is a mutation of `games/nim/nim.rsm` or
//! `games/war/war.rsm` that must report it, at the line and on the text the
//! brief (docs/ux/US-104.md, sections 6, 7 and 10) asks for: "the smallest
//! span: the name in a declaration, one token, the expression of a type
//! error". For each code there is also a near miss, a similar file that must
//! not report it (false alarms). Expectations come from the spec and the
//! brief, not from the implementation.
//!
//! E2035 - E2037 come with `--param` (US-105) and E2040 - E2047 with the
//! US-207 constructs (US-208); they are not part of this story.

use rs_dsl::{Diagnostic, Report, Severity, Span};

// The examples are read at run time through tester_common, not with
// include_str!: the scratch workspaces of the US-002 and US-005 tests copy
// only crates/.
mod tester_common;

use tester_common::{nim, war};

fn base(game: &str) -> &'static str {
    if game == "nim" { nim() } else { war() }
}

/// Applies line edits to `text`: `(n, "=new")` replaces line n, `(n, "+new")`
/// inserts after line n (`\n` in `new` makes several lines), `(n, "-")`
/// deletes line n. Line numbers are those of the original text.
fn mutate(text: &str, edits: &[(usize, &str)]) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let mut edits = edits.to_vec();
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (n, e) in edits {
        if let Some(new) = e.strip_prefix('=') {
            lines[n - 1] = new.to_owned();
        } else if let Some(new) = e.strip_prefix('+') {
            for (i, l) in new.split('\n').enumerate() {
                lines.insert(n + i, l.to_owned());
            }
        } else {
            lines.remove(n - 1);
        }
    }
    lines.join("\n")
}

/// The text a one-line span marks.
fn marked(src: &str, span: Span) -> String {
    let line = src.split('\n').nth(span.line as usize - 1).unwrap_or("");
    let line = line.strip_suffix('\r').unwrap_or(line);
    let line = line.strip_prefix('\u{feff}').unwrap_or(line);
    if span.end_line != span.line {
        return format!(
            "<{}:{}-{}:{}>",
            span.line, span.column, span.end_line, span.end_column
        );
    }
    line.chars()
        .skip(span.column as usize - 1)
        .take((span.end_column - span.column) as usize)
        .collect()
}

fn code(d: &Diagnostic) -> String {
    format!("{:?}", d.code)
}

fn codes(r: &Report) -> Vec<String> {
    r.diagnostics.iter().map(code).collect()
}

fn dump(src: &str, r: &Report) -> String {
    r.diagnostics
        .iter()
        .map(|d| {
            format!(
                "{} {}:{} {:?} [{}] {:?}",
                code(d),
                d.span.line,
                d.span.column,
                d.message,
                marked(src, d.span),
                d.label
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

struct Hit {
    id: &'static str,
    game: &'static str,
    edits: &'static [(usize, &'static str)],
    code: &'static str,
    line: u32,
    marks: &'static str,
}

const HITS: &[Hit] = &[
    Hit {
        id: "E2001 turn missing",
        game: "nim",
        edits: &[
            (56, "-"),
            (57, "-"),
            (58, "-"),
            (59, "-"),
            (60, "-"),
            (61, "-"),
            (62, "-"),
            (63, "-"),
            (64, "-"),
        ],
        code: "E2001",
        line: 57,
        marks: "actions",
    },
    Hit {
        // Orchestrator, US-104 fix round (decision D, spec section 14): an
        // absent `end` and an empty one give the same code, E2019.
        id: "E2019 end missing",
        game: "nim",
        edits: &[
            (76, "-"),
            (77, "-"),
            (78, "-"),
            (79, "-"),
            (80, "-"),
            (81, "-"),
            (82, "-"),
        ],
        code: "E2019",
        line: 77,
        marks: "invariants",
    },
    Hit {
        id: "E2001 players missing",
        game: "war",
        edits: &[(14, "-"), (15, "-"), (16, "-")],
        code: "E2001",
        line: 15,
        marks: "components",
    },
    Hit {
        id: "E2002 unknown name",
        game: "war",
        edits: &[(95, "=    when: turns >= max_turn")],
        code: "E2002",
        line: 95,
        marks: "max_turn",
    },
    Hit {
        id: "E2002 unknown function",
        game: "war",
        edits: &[(
            102,
            "=  invariant cards_in_piles: summ(count(pile(p)) for p in players) == 52",
        )],
        code: "E2002",
        line: 102,
        marks: "summ",
    },
    Hit {
        id: "E2003 unknown zone (brief ex. 4)",
        game: "nim",
        edits: &[(71, "=      move amount from heap(which) to taknen")],
        code: "E2003",
        line: 71,
        marks: "taknen",
    },
    Hit {
        id: "E2003 unknown zone in count (brief ex. 11)",
        game: "war",
        edits: &[(
            102,
            "=  invariant cards_in_piles: sum(count(pile(p)) + count(battle(p)) for p in players) + count(box) + count(discard_pile) == 52",
        )],
        code: "E2003",
        line: 102,
        marks: "discard_pile",
    },
    Hit {
        id: "E2003 unknown start zone",
        game: "nim",
        edits: &[(35, "=    start: suply")],
        code: "E2003",
        line: 35,
        marks: "suply",
    },
    Hit {
        id: "E2004 unknown action",
        game: "nim",
        edits: &[(62, "=    choose: tkae")],
        code: "E2004",
        line: 62,
        marks: "tkae",
    },
    Hit {
        id: "E2005 unknown type",
        game: "nim",
        edits: &[(
            68,
            "=  action take(which: heapname, amount: int 1 to max_take) {",
        )],
        code: "E2005",
        line: 68,
        marks: "heapname",
    },
    Hit {
        id: "E2005 unknown per key",
        game: "nim",
        edits: &[(44, "=  zone heap per heapname { visibility: public }")],
        code: "E2005",
        line: 44,
        marks: "heapname",
    },
    Hit {
        id: "E2006 duplicate",
        game: "nim",
        edits: &[(30, "+  enum taken { a1 }")],
        code: "E2006",
        line: 48,
        marks: "taken",
    },
    Hit {
        id: "E2006 predeclared",
        game: "nim",
        edits: &[(21, "+  param count: int 1 to 2 = 1")],
        code: "E2006",
        line: 22,
        marks: "count",
    },
    Hit {
        id: "E2006 enum value vs zone",
        game: "nim",
        edits: &[(30, "=  enum heap_name { left, middle, right, taken }")],
        code: "E2006",
        line: 47,
        marks: "taken",
    },
    Hit {
        id: "E2007 let hides zone",
        game: "war",
        edits: &[(67, "+      let battle = 1")],
        code: "E2007",
        line: 68,
        marks: "battle",
    },
    Hit {
        id: "E2007 parameter hides zone",
        game: "nim",
        edits: &[(
            68,
            "=  action take(which: heap_name, amount: int 1 to max_take, taken: bool) {",
        )],
        code: "E2007",
        line: 68,
        marks: "taken",
    },
    Hit {
        id: "E2007 comprehension variable hides action",
        game: "nim",
        edits: &[(
            79,
            "=    when: all(count(heap(take)) == 0 for take in heap_name)",
        )],
        code: "E2007",
        line: 79,
        marks: "take",
    },
    Hit {
        id: "E2007 local hides local",
        game: "war",
        edits: &[(67, "+      let mine = 2")],
        code: "E2007",
        line: 68,
        marks: "mine",
    },
    Hit {
        id: "E2008 when int (brief ex. 5)",
        game: "nim",
        edits: &[(79, "=    when: count(taken)")],
        code: "E2008",
        line: 79,
        marks: "count(taken)",
    },
    Hit {
        id: "E2008 invariant int",
        game: "nim",
        edits: &[(86, "=  invariant supply_empty_after_setup: count(supply)")],
        code: "E2008",
        line: 86,
        marks: "count(supply)",
    },
    Hit {
        id: "E2008 enum compared with int",
        game: "nim",
        edits: &[(69, "=    require { which == 1 }")],
        code: "E2008",
        line: 69,
        marks: "1",
    },
    Hit {
        id: "E2008 win of an int",
        game: "nim",
        edits: &[(80, "=    outcome: win(1)")],
        code: "E2008",
        line: 80,
        marks: "1",
    },
    Hit {
        id: "E2008 per key as a set",
        game: "war",
        edits: &[(
            89,
            "=    when: count(pile(player)) == 0 and all(true for x in player)",
        )],
        code: "E2008",
        line: 89,
        marks: "player",
    },
    Hit {
        id: "E2009 zone without key",
        game: "nim",
        edits: &[(69, "=    require { count(heap) >= amount }")],
        code: "E2009",
        line: 69,
        marks: "heap",
    },
    Hit {
        id: "E2009 zone with a key it does not take",
        game: "nim",
        edits: &[(71, "=      move amount from heap(which) to taken(which)")],
        code: "E2009",
        line: 71,
        marks: "taken(which)",
    },
    Hit {
        id: "E2009 arity",
        game: "war",
        edits: &[(
            67,
            "=      let theirs = top(battle(next(actor, actor))).rank",
        )],
        code: "E2009",
        line: 67,
        marks: "next(actor, actor)",
    },
    Hit {
        id: "E2010 unknown field",
        game: "war",
        edits: &[(66, "=      let mine = top(battle(actor)).rnk")],
        code: "E2010",
        line: 66,
        marks: "top(battle(actor)).rnk",
    },
    Hit {
        id: "E2011 owner on per heap_name (brief ex. 5)",
        game: "nim",
        edits: &[(44, "=  zone heap per heap_name { visibility: owner }")],
        code: "E2011",
        line: 44,
        marks: "owner",
    },
    Hit {
        id: "E2011 owner without per",
        game: "nim",
        edits: &[(47, "=  zone taken { visibility: owner }")],
        code: "E2011",
        line: 47,
        marks: "owner",
    },
    Hit {
        id: "E2012 actor in invariant",
        game: "nim",
        edits: &[(
            86,
            "=  invariant supply_empty_after_setup: seat(actor) == 1",
        )],
        code: "E2012",
        line: 86,
        marks: "actor",
    },
    Hit {
        id: "E2012 actor in setup",
        game: "war",
        edits: &[(48, "+  move 0 from box to pile(actor)")],
        code: "E2012",
        line: 49,
        marks: "actor",
    },
    Hit {
        id: "E2013 copies from state",
        game: "nim",
        edits: &[(34, "=    copies: count(taken)")],
        code: "E2013",
        line: 34,
        marks: "count(taken)",
    },
    Hit {
        id: "E2013 action range from state",
        game: "nim",
        edits: &[(
            68,
            "=  action take(which: heap_name, amount: int 1 to count(taken)) {",
        )],
        code: "E2013",
        line: 68,
        marks: "count(taken)",
    },
    Hit {
        id: "E2014 empty param range",
        game: "nim",
        edits: &[(21, "=  param max_take: int 5 to 1 = 3")],
        code: "E2014",
        line: 21,
        marks: "int 5 to 1",
    },
    Hit {
        id: "E2014 default outside",
        game: "nim",
        edits: &[(21, "=  param max_take: int 1 to 20 = 30")],
        code: "E2014",
        line: 21,
        marks: "30",
    },
    Hit {
        id: "E2014 counter default outside",
        game: "nim",
        edits: &[
            (30, "+  counter round: int 0 to 10 = 11"),
            (71, "+      round += 0"),
        ],
        code: "E2014",
        line: 31,
        marks: "11",
    },
    Hit {
        id: "E2015 two kinds in heap",
        game: "nim",
        edits: &[(36, "+  token pebble { start: heap(left) }")],
        code: "E2015",
        line: 72,
        marks: "heap(which)",
    },
    Hit {
        id: "E2015 deal from unordered",
        game: "war",
        edits: &[(30, "=    ordered: false"), (48, "-")],
        code: "E2015",
        line: 48,
        marks: "box",
    },
    Hit {
        id: "E2016 top (brief ex. 7)",
        game: "war",
        edits: &[(43, "=    ordered: false")],
        code: "E2016",
        line: 66,
        marks: "top(battle(actor))",
    },
    Hit {
        id: "E2016 bottom of",
        game: "nim",
        edits: &[(71, "=      move amount from heap(which) to bottom of taken")],
        code: "E2016",
        line: 71,
        marks: "taken",
    },
    Hit {
        id: "E2016 shuffle",
        game: "war",
        edits: &[(30, "=    ordered: false")],
        code: "E2016",
        line: 48,
        marks: "shuffle box",
    },
    Hit {
        id: "E2017 zone without source",
        game: "nim",
        edits: &[
            (47, "+  zone discard { visibility: public }"),
            (86, "+  invariant discard_empty: count(discard) == 0"),
        ],
        code: "E2017",
        line: 48,
        marks: "discard",
    },
    Hit {
        id: "E2018 action never offered",
        game: "nim",
        edits: &[(
            73,
            "+  action pass {\n    effect {\n      move 0 from supply to taken\n    }\n  }",
        )],
        code: "E2018",
        line: 74,
        marks: "pass",
    },
    Hit {
        id: "E2019 end without condition",
        game: "nim",
        edits: &[(77, "-"), (78, "-"), (79, "-"), (80, "-"), (81, "-")],
        code: "E2019",
        line: 76,
        marks: "end",
    },
    Hit {
        id: "E2020 assign to param",
        game: "nim",
        edits: &[(71, "+      max_take = 3")],
        code: "E2020",
        line: 72,
        marks: "max_take",
    },
    Hit {
        id: "E2020 assign to local",
        game: "war",
        edits: &[(67, "+      mine = 3")],
        code: "E2020",
        line: 68,
        marks: "mine",
    },
    Hit {
        id: "E2021 shuffle in cost",
        game: "war",
        edits: &[(61, "+    cost {\n      shuffle box\n    }")],
        code: "E2021",
        line: 63,
        marks: "shuffle",
    },
    Hit {
        id: "E2021 let in cost",
        game: "war",
        edits: &[(61, "+    cost {\n      let z = 1\n    }")],
        code: "E2021",
        line: 63,
        marks: "let",
    },
    Hit {
        id: "E2021 roll in final",
        game: "war",
        edits: &[
            (23, "+  counter score per player: int 0 to 10 = 0"),
            (96, "=    outcome: by_score"),
            (
                98,
                "+\nscoring {\n  final {\n    let r = roll 1 to 2\n  }\n  rank_by: score\n}",
            ),
        ],
        code: "E2021",
        line: 103,
        marks: "roll",
    },
    Hit {
        id: "E2022 deal to a zone without per player",
        game: "nim",
        edits: &[(53, "+  deal 0 from supply to taken")],
        code: "E2022",
        line: 54,
        marks: "taken",
    },
    Hit {
        id: "E2023 start in a per player zone",
        game: "war",
        edits: &[(23, "+  token chip { start: pile }")],
        code: "E2023",
        line: 24,
        marks: "pile",
    },
    Hit {
        id: "E2024 listed twice (brief ex. 5)",
        game: "nim",
        edits: &[(62, "=    choose: take, take")],
        code: "E2024",
        line: 62,
        marks: "take",
    },
    Hit {
        id: "E2025 rank_by a param",
        game: "war",
        edits: &[
            (96, "=    outcome: by_score"),
            (98, "+\nscoring {\n  rank_by: max_turns\n}"),
        ],
        code: "E2025",
        line: 101,
        marks: "max_turns",
    },
    Hit {
        id: "E2026 by_score without scoring",
        game: "war",
        edits: &[(96, "=    outcome: by_score")],
        code: "E2026",
        line: 96,
        marks: "by_score",
    },
    Hit {
        id: "E2027 per a zone",
        game: "nim",
        edits: &[(30, "+  counter c per supply: int 0 to 1 = 0")],
        code: "E2027",
        line: 31,
        marks: "supply",
    },
    Hit {
        id: "E2028 too many combinations",
        game: "nim",
        edits: &[(
            68,
            "=  action take(which: heap_name, amount: int 1 to max_take * 10_000) {",
        )],
        code: "E2028",
        line: 68,
        marks: "take",
    },
    Hit {
        id: "E2029 no players",
        game: "nim",
        edits: &[(25, "=  count: 0")],
        code: "E2029",
        line: 25,
        marks: "0",
    },
    Hit {
        id: "E2029 too many players",
        game: "nim",
        edits: &[(25, "=  count: 2 to 65")],
        code: "E2029",
        line: 25,
        marks: "2 to 65",
    },
    Hit {
        id: "E2030 duplicate assumption",
        game: "nim",
        edits: &[(61, "+    @assume A1 \"Again.\"")],
        code: "E2030",
        line: 62,
        marks: "@assume A1",
    },
    Hit {
        id: "E2031 edge to itself",
        game: "nim",
        edits: &[(
            37,
            "+\nboard {\n  graph map {\n    node city { c1, c2 }\n    edge road {\n      c1_c1: c1, c1\n    }\n  }\n}",
        )],
        code: "E2031",
        line: 43,
        marks: "c1_c1",
    },
    Hit {
        id: "E2032 grid width 0 from a param",
        game: "nim",
        edits: &[(
            37,
            "+\nboard {\n  grid field {\n    cell square\n    width: max_take - 3\n    height: 2\n  }\n}",
        )],
        code: "E2032",
        line: 42,
        marks: "max_take - 3",
    },
    Hit {
        id: "E2033 too many components",
        game: "nim",
        edits: &[(34, "=    copies: max_take * 700_000")],
        code: "E2033",
        line: 33,
        marks: "stone",
    },
    Hit {
        id: "E2034 negative copies",
        game: "nim",
        edits: &[(34, "=    copies: max_take - 5")],
        code: "E2034",
        line: 34,
        marks: "max_take - 5",
    },
    Hit {
        id: "E2038 emptied without key",
        game: "war",
        edits: &[(
            84,
            "+\ntriggers {\n  trigger t {\n    on: emptied(pile)\n    effect {\n      shuffle box\n    }\n  }\n}",
        )],
        code: "E2038",
        line: 88,
        marks: "pile",
    },
    Hit {
        id: "E2038 emptied with a key that is not fixed",
        game: "war",
        edits: &[(
            84,
            "+\ntriggers {\n  trigger t per player {\n    on: emptied(pile(next(player)))\n    effect {\n      shuffle box\n    }\n  }\n}",
        )],
        code: "E2038",
        line: 88,
        marks: "pile(next(player))",
    },
    Hit {
        id: "E2039 deal from its own target",
        game: "war",
        edits: &[
            (
                83,
                "+  action redeal {\n    effect {\n      deal all from pile(actor) to pile\n    }\n  }",
            ),
            (56, "=  step main { choose: flip, redeal }"),
        ],
        code: "E2039",
        line: 86,
        marks: "pile(actor)",
    },
    Hit {
        id: "W2101 assumption",
        game: "nim",
        edits: &[],
        code: "W2101",
        line: 61,
        marks: "@assume A1",
    },
    Hit {
        id: "W2102 unused param",
        game: "nim",
        edits: &[(21, "+  param unused_p: int 1 to 2 = 1")],
        code: "W2102",
        line: 22,
        marks: "unused_p",
    },
    Hit {
        id: "W2102 unused enum",
        game: "nim",
        edits: &[(30, "+  enum color { red }")],
        code: "W2102",
        line: 31,
        marks: "color",
    },
    Hit {
        id: "W2102 unused counter",
        game: "nim",
        edits: &[(30, "+  counter round: int 0 to 1 = 0")],
        code: "W2102",
        line: 31,
        marks: "round",
    },
    Hit {
        id: "W2103 require false",
        game: "nim",
        edits: &[(69, "=    require { false }")],
        code: "W2103",
        line: 69,
        marks: "false",
    },
    Hit {
        id: "W2103 require false with the defaults",
        game: "nim",
        edits: &[(69, "=    require { max_take > 20 }")],
        code: "W2103",
        line: 69,
        marks: "max_take > 20",
    },
];

/// Near misses: similar files that must not report `code`.
/// Line edits for `mutate`.
type Edits = &'static [(usize, &'static str)];

const MISSES: &[(&str, &str, Edits, &str)] = &[
    (
        "E2001 optional sections missing",
        "war",
        &[
            (100, "-"),
            (101, "-"),
            (102, "-"),
            (103, "-"),
            (104, "-"),
            (105, "-"),
            (106, "-"),
            (107, "-"),
            (108, "-"),
        ],
        "E2001",
    ),
    ("E2002 local from let", "war", &[], "E2002"),
    ("E2002 per key `player`", "war", &[], "E2002"),
    (
        "E2002 contextual value as a name",
        "nim",
        &[
            (30, "+  counter owner: int 0 to 1 = 0"),
            (71, "+      owner = 1"),
        ],
        "E2002",
    ),
    (
        "E2003 zone used as a set",
        "war",
        &[(67, "+      let n = count(battle(actor))")],
        "E2003",
    ),
    (
        "E2004 action named draw",
        "nim",
        &[
            (62, "=    choose: take, draw"),
            (
                73,
                "+  action draw {\n    effect {\n      move 0 from supply to taken\n    }\n  }",
            ),
        ],
        "E2004",
    ),
    (
        "E2005 bool and int types",
        "nim",
        &[(
            68,
            "=  action take(which: heap_name, amount: int 1 to max_take, b: bool) {",
        )],
        "E2005",
    ),
    ("E2006 card field named like its enum", "war", &[], "E2006"),
    (
        "E2006 contextual value as a name",
        "nim",
        &[
            (30, "+  counter public: int 0 to 1 = 0"),
            (71, "+      public = 1"),
        ],
        "E2006",
    ),
    ("E2007 per key binds player (spec 6.2)", "war", &[], "E2007"),
    ("E2007 two sibling loops reuse p", "war", &[], "E2007"),
    (
        "E2007 copies field binding (spec 6.5)",
        "war",
        &[(
            23,
            "=  card playing_card(rank: int 2 to 14, suit: suit) {\n    copies: 1 + rank - rank\n    start: box\n  }",
        )],
        "E2007",
    ),
    (
        "E2008 compared ints",
        "nim",
        &[(
            69,
            "=    require { count(heap(which)) >= amount and amount > 0 }",
        )],
        "E2008",
    ),
    ("E2009 zone keyed with its key", "nim", &[], "E2009"),
    ("E2010 field of an ordered zone", "war", &[], "E2010"),
    (
        "E2011 owner on per player",
        "war",
        &[(35, "=    visibility: owner")],
        "E2011",
    ),
    (
        "E2012 actor in an end condition",
        "nim",
        &[(
            79,
            "=    when: all(count(heap(h)) == 0 for h in heap_name) and seat(actor) >= 1",
        )],
        "E2012",
    ),
    (
        "E2013 copies from params",
        "nim",
        &[(
            34,
            "=    copies: max_take * count(players) + min(left_size, 2)",
        )],
        "E2013",
    ),
    (
        "E2014 one-value range",
        "nim",
        &[(21, "=  param max_take: int 3 to 3 = 3")],
        "E2014",
    ),
    (
        "E2014 negative bounds",
        "nim",
        &[
            (30, "+  counter round: int -5 to -1 = -3"),
            (71, "+      round -= 0"),
        ],
        "E2014",
    ),
    (
        "E2015 move from unordered heap of identical tokens",
        "nim",
        &[],
        "E2015",
    ),
    (
        "E2015 move all from unordered",
        "war",
        &[
            (43, "=    ordered: false"),
            (66, "=      let mine = 1"),
            (67, "=      let theirs = 1"),
        ],
        "E2015",
    ),
    ("E2016 top of ordered", "war", &[], "E2016"),
    (
        "E2017 zone filled by a move",
        "nim",
        &[
            (47, "+  zone discard { visibility: public }"),
            (71, "+      move 0 from taken to discard"),
        ],
        "E2017",
    ),
    (
        "E2018 action in a second step",
        "nim",
        &[
            (63, "+  step second { choose: pass }"),
            (
                73,
                "+  action pass {\n    effect {\n      move 0 from supply to taken\n    }\n  }",
            ),
        ],
        "E2018",
    ),
    (
        "E2019 one condition",
        "war",
        &[(93, "-"), (94, "-"), (95, "-"), (96, "-"), (97, "-")],
        "E2019",
    ),
    (
        "E2020 assign to counter",
        "nim",
        &[
            (30, "+  counter round: int 0 to 1_000 = 0"),
            (71, "+      round += 1"),
        ],
        "E2020",
    ),
    (
        "E2021 move in cost",
        "war",
        &[(
            61,
            "+    cost {\n      move 0 from box to pile(actor)\n    }",
        )],
        "E2021",
    ),
    (
        "E2021 let in final",
        "war",
        &[
            (23, "+  counter score per player: int 0 to 10 = 0"),
            (96, "=    outcome: by_score"),
            (
                98,
                "+\nscoring {\n  final {\n    let r = 1\n    score(1 + 0 - 0 + seat(next(next(r_p)))) = 0\n  }\n  rank_by: score\n}",
            ),
        ],
        "E2021",
    ),
    ("E2022 deal to per player", "war", &[], "E2022"),
    (
        "E2023 start with a constant key",
        "nim",
        &[(
            36,
            "+  token pebble {\n    copies: 0\n    start: heap(left)\n  }",
        )],
        "E2023",
    ),
    (
        "E2024 two actions once each",
        "nim",
        &[
            (62, "=    choose: take, pass"),
            (
                73,
                "+  action pass {\n    effect {\n      move 0 from supply to taken\n    }\n  }",
            ),
        ],
        "E2024",
    ),
    (
        "E2025 rank_by per player counter",
        "war",
        &[
            (23, "+  counter score per player: int 0 to 10 = 0"),
            (96, "=    outcome: by_score"),
            (98, "+\nscoring {\n  rank_by: score\n}"),
        ],
        "E2025",
    ),
    (
        "E2026 by_score with scoring",
        "war",
        &[
            (23, "+  counter score per player: int 0 to 10 = 0"),
            (96, "=    outcome: by_score"),
            (98, "+\nscoring {\n  rank_by: score\n}"),
        ],
        "E2026",
    ),
    (
        "E2027 per enum",
        "nim",
        &[
            (30, "+  counter c per heap_name: int 0 to 1 = 0"),
            (71, "+      c(which) = 1"),
        ],
        "E2027",
    ),
    (
        "E2028 exactly 65_536",
        "nim",
        &[
            (68, "=  action take(amount: int 1 to 65_536) {"),
            (69, "=    require { count(heap(left)) >= amount }"),
            (71, "=      move amount from heap(left) to taken"),
        ],
        "E2028",
    ),
    (
        "E2029 1 to 64",
        "nim",
        &[(25, "=  count: 1 to 64")],
        "E2029",
    ),
    (
        "E2030 A1 and A2",
        "nim",
        &[(61, "+    @assume A2 \"Another.\"")],
        "E2030",
    ),
    (
        "E2031 edge between two nodes",
        "nim",
        &[(
            37,
            "+\nboard {\n  graph map {\n    node city { c1, c2 }\n    edge road {\n      c1_c2: c1, c2\n    }\n  }\n}",
        )],
        "E2031",
    ),
    (
        "E2032 1 x 1 grid",
        "nim",
        &[(
            37,
            "+\nboard {\n  grid field {\n    cell square\n    width: 1\n    height: 1\n  }\n}",
        )],
        "E2032",
    ),
    (
        "E2033 exactly 1_048_576",
        "nim",
        &[(34, "=    copies: 1_048_576")],
        "E2033",
    ),
    (
        "E2034 zero copies",
        "nim",
        &[(34, "=    copies: max_take - 3")],
        "E2034",
    ),
    (
        "E2038 emptied with a constant key",
        "nim",
        &[(
            74,
            "+\ntriggers {\n  trigger t {\n    on: emptied(heap(left))\n    effect {\n      move 0 from supply to taken\n    }\n  }\n}",
        )],
        "E2038",
    ),
    (
        "E2038 emptied with the per key",
        "nim",
        &[(
            74,
            "+\ntriggers {\n  trigger t per heap_name {\n    on: emptied(heap(heap_name))\n    effect {\n      move 0 from supply to taken\n    }\n  }\n}",
        )],
        "E2038",
    ),
    ("E2039 deal from a deck", "war", &[], "E2039"),
    (
        "W2102 param used only in copies",
        "nim",
        &[
            (21, "+  param extra: int 0 to 2 = 0"),
            (
                34,
                "=    copies: left_size + middle_size + right_size + extra",
            ),
        ],
        "W2102",
    ),
    ("W2102 enum used only as a type", "nim", &[], "W2102"),
    (
        "W2103 require true with the defaults",
        "nim",
        &[(69, "=    require { max_take > 2 }")],
        "W2103",
    ),
    ("W2103 require that reads state", "nim", &[], "W2103"),
];

// US-104 D-6 D-7
#[test]
fn every_v0_validation_code_is_reported_where_the_brief_puts_it() {
    let mut failures = Vec::new();
    for h in HITS {
        let src = mutate(base(h.game), h.edits);
        let r = rs_dsl::check(&src);
        let found = r
            .diagnostics
            .iter()
            .any(|d| code(d) == h.code && d.span.line == h.line && marked(&src, d.span) == h.marks);
        if !found {
            failures.push(format!(
                "{}: expected {} at line {} on `{}`, got:\n{}",
                h.id,
                h.code,
                h.line,
                h.marks,
                dump(&src, &r)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// US-104 D-6 (no false alarms)
#[test]
fn near_misses_do_not_report_the_code() {
    let mut failures = Vec::new();
    for (id, game, edits, c) in MISSES {
        let src = mutate(base(game), edits);
        let r = rs_dsl::check(&src);
        if r.program.is_none() {
            failures.push(format!(
                "{id}: the near miss does not parse:\n{}",
                dump(&src, &r)
            ));
        } else if codes(&r).iter().any(|x| x == c) {
            failures.push(format!("{id}: {c} reported:\n{}", dump(&src, &r)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// US-104 D-7: every error of the table has a location, a label and a help
// line (brief, section 6: "Każdy błąd E1xxx i E2xxx ma miejsce i help");
// the tool's text is ASCII, lowercase, without a final period.
#[test]
fn every_diagnostic_has_location_help_and_ascii_text() {
    let mut failures = Vec::new();
    for h in HITS {
        let src = mutate(base(h.game), h.edits);
        for d in rs_dsl::check(&src).diagnostics {
            let texts = [Some(&d.message), d.label.as_ref(), d.help.as_ref()];
            let ok = !d.span.is_unknown()
                && d.help.as_ref().is_some_and(|h| !h.is_empty())
                && texts.iter().flatten().all(|t| t.is_ascii())
                && d.notes().iter().all(|t| t.is_ascii())
                && !d.message.ends_with('.')
                && d.message
                    .chars()
                    .next()
                    .is_some_and(|c| !c.is_ascii_uppercase());
            if !ok {
                failures.push(format!(
                    "{}: {} {:?} {:?} {:?}",
                    h.id,
                    code(&d),
                    d.message,
                    d.label,
                    d.help
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Labels, notes and help lines that the brief gives word for word.
// US-104 D-7
#[test]
fn texts_of_the_brief_examples() {
    type Case = (
        &'static str,
        Edits,
        &'static str,
        &'static str,
        &'static [&'static str],
        &'static str,
    );
    let cases: &[Case] = &[
        // Example 4.
        (
            "nim",
            &[(71, "=      move amount from heap(which) to taknen")],
            "E2003",
            "no zone with this name",
            &[],
            "did you mean `taken`? (declared at line 47)",
        ),
        // Example 5.
        (
            "nim",
            &[(44, "=  zone heap per heap_name { visibility: owner }")],
            "E2011",
            "`heap` is `per heap_name`",
            &[],
            "use `public` or `hidden`, or declare the zone `per player`",
        ),
        (
            "nim",
            &[(62, "=    choose: take, take")],
            "E2024",
            "second `take`",
            &[],
            "remove the second `take`",
        ),
        (
            "nim",
            &[(79, "=    when: count(taken)")],
            "E2008",
            "`when` needs a condition, this is a number",
            &[],
            "compare the number, for example `count(taken) > 0`",
        ),
        // Example 7.
        (
            "war",
            &[(43, "=    ordered: false")],
            "E2016",
            "`battle` has no top",
            &[
                "also at line 67",
                "only an ordered zone has a top and a bottom",
            ],
            "change `ordered: false` to `ordered: true` in zone `battle` (line 43)",
        ),
        // Example 11.
        (
            "war",
            &[(
                102,
                "=  invariant cards_in_piles: sum(count(pile(p)) + count(battle(p)) for p in players) + count(box) + count(discard_pile) == 52",
            )],
            "E2003",
            "no zone with this name",
            &[],
            "declare `zone discard_pile` in `zones`, or use one of: `box`, `pile`, `battle`",
        ),
        // Example 13.
        (
            "war",
            &[(34, "=  zone piles per player {")],
            "E2003",
            "no zone with this name",
            &["also used at lines 64, 70, 74, 79, 89 and 102"],
            "did you mean `piles`? (declared at line 34)",
        ),
        // Example 14B (two tabs).
        (
            "war",
            &[(95, "=\t\twhen: turns >= max_turn")],
            "E2002",
            "not declared",
            &[],
            "did you mean `max_turns`? (declared at line 11)",
        ),
        // Example 1.
        (
            "nim",
            &[],
            "W2101",
            "not confirmed yet",
            &["it applies to `choose` at line 62"],
            "delete this line to confirm it, or change the rule below it",
        ),
        (
            "war",
            &[],
            "W2101",
            "not confirmed yet",
            &["it applies to the `for` statement at line 78"],
            "delete this line to confirm it, or change the rule below it",
        ),
    ];
    let mut failures = Vec::new();
    for (game, edits, c, label, notes, help) in cases {
        let src = mutate(base(game), edits);
        let r = rs_dsl::check(&src);
        let Some(d) = r.diagnostics.iter().find(|d| code(d) == *c) else {
            failures.push(format!("{c}: missing\n{}", dump(&src, &r)));
            continue;
        };
        let got_notes: Vec<&str> = d.notes().iter().map(String::as_str).collect();
        if d.label.as_deref() != Some(*label)
            || got_notes != *notes
            || d.help.as_deref() != Some(*help)
        {
            failures.push(format!("{c}: {:?} {got_notes:?} {:?}", d.label, d.help));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// US-104 brief section 5 ("Bez kaskad"): a name that cannot be resolved
// switches off E2017, E2018 and W2102, and a wrong expression type gives no
// second E2008.
#[test]
fn no_cascades_after_an_unknown_name() {
    let cases: &[(&str, &[(usize, &str)])] = &[
        // Example 4: `taken` has no source any more.
        (
            "nim",
            &[(71, "=      move amount from heap(which) to taknen")],
        ),
        // Example 13: `piles` has no source and is never used.
        ("war", &[(34, "=  zone piles per player {")]),
        // Example 14B: `max_turns` looks unused.
        ("war", &[(95, "=\t\twhen: turns >= max_turn")]),
        // An unknown type in an action, an unreachable action elsewhere.
        (
            "nim",
            &[
                (
                    68,
                    "=  action take(which: heapname, amount: int 1 to max_take) {",
                ),
                (
                    73,
                    "+  action pass {\n    effect {\n      move 0 from supply to taken\n    }\n  }",
                ),
            ],
        ),
        // An unknown action in `choose`: `take` is not offered any more.
        ("nim", &[(62, "=    choose: tkae")]),
    ];
    for (game, edits) in cases {
        let src = mutate(base(game), edits);
        let r = rs_dsl::check(&src);
        let c = codes(&r);
        assert!(
            c.iter()
                .all(|x| !["E2017", "E2018", "W2102"].contains(&x.as_str())),
            "{edits:?}:\n{}",
            dump(&src, &r)
        );
        assert_eq!(r.errors(), 1, "{edits:?}:\n{}", dump(&src, &r));
    }
    // `-` of a bool inside a bool expression: one E2008, not one per operator.
    let src = mutate(
        nim(),
        &[(
            69,
            "=    require { count(heap(which)) >= amount + true + true }",
        )],
    );
    let r = rs_dsl::check(&src);
    assert_eq!(
        codes(&r).iter().filter(|c| *c == "E2008").count(),
        1,
        "{}",
        dump(&src, &r)
    );
}

// US-104 brief section 5 ("Łączenie powtórzeń") and orchestrator decision
// 1: repeated diagnostics are merged into the first place, the others are
// in `related` and in a note.
#[test]
fn repeated_diagnostics_are_merged_with_related_places() {
    let src = mutate(war(), &[(34, "=  zone piles per player {")]);
    let r = rs_dsl::check(&src);
    let d = r
        .diagnostics
        .iter()
        .find(|d| code(d) == "E2003")
        .expect("E2003");
    assert_eq!((d.span.line, d.span.column), (49, 24));
    let lines: Vec<u32> = d.related().iter().map(|s| s.line).collect();
    assert_eq!(lines, [64, 70, 74, 79, 89, 102]);
    for s in d.related() {
        assert_eq!(marked(&src, *s), "pile", "{s:?}");
    }
    assert_eq!(codes(&r).iter().filter(|c| *c == "E2003").count(), 1);
    // More than 10 places: at most 10 numbers, then `and N more`.
    let mut edits = [(67usize, String::new())];
    edits[0].1 = "+".to_owned()
        + &(0..14)
            .map(|i| format!("      let x{i} = top(battel(actor)).rank"))
            .collect::<Vec<_>>()
            .join("\n");
    let e: Vec<(usize, &str)> = edits.iter().map(|(n, s)| (*n, s.as_str())).collect();
    let src = mutate(war(), &e);
    let r = rs_dsl::check(&src);
    let d = r
        .diagnostics
        .iter()
        .find(|d| code(d) == "E2003")
        .expect("E2003");
    assert_eq!(d.related().len(), 13, "{:?}", d.notes());
    assert!(
        d.notes().first().is_some_and(|n| n.ends_with("and 3 more")),
        "{:?}",
        d.notes()
    );
}

// Diagnostics with a `suggestion` are not merged (brief section 5).
#[test]
fn diagnostics_with_a_suggestion_are_not_merged() {
    let src = mutate(nim(), &[(62, "=    choose: take, take, take")]);
    let r = rs_dsl::check(&src);
    let e2024: Vec<&Diagnostic> = r
        .diagnostics
        .iter()
        .filter(|d| code(d) == "E2024")
        .collect();
    assert_eq!(e2024.len(), 2, "{}", dump(&src, &r));
    assert!(
        e2024
            .iter()
            .all(|d| d.suggestion().is_some() && d.related().is_empty())
    );
}

// `related` holds the *other* places of the same error (Details::related),
// never the place of the diagnostic itself.
#[test]
fn related_never_repeats_the_location_of_the_diagnostic() {
    let cases: &[(&str, &[(usize, &str)])] = &[
        ("nim", &[(61, "+    @assume A1 \"Again.\"")]),
        ("war", &[(62, "+      @assume A1 \"Again.\"")]),
        ("war", &[(43, "=    ordered: false")]),
        ("war", &[(34, "=  zone piles per player {")]),
    ];
    for (game, edits) in cases {
        let src = mutate(base(game), edits);
        for d in rs_dsl::check(&src).diagnostics {
            assert!(
                !d.related().contains(&d.span),
                "{} at {:?} lists itself in related: {:?}",
                code(&d),
                d.span,
                d.related()
            );
        }
    }
}

// US-104 brief section 5 ("Kolejność"): errors first, then warnings, each
// group by line, column, code.
#[test]
fn errors_come_before_warnings_and_each_group_is_sorted() {
    for h in HITS {
        let src = mutate(base(h.game), h.edits);
        let r = rs_dsl::check(&src);
        let keys: Vec<(bool, u32, u32, String)> = r
            .diagnostics
            .iter()
            .map(|d| {
                (
                    d.severity() != Severity::Error,
                    d.span.line,
                    d.span.column,
                    code(d),
                )
            })
            .collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted, "{}", h.id);
    }
}

// spec section 14: "Validation runs on the AST"; `validate` without the
// source marks nodes instead of names, but must find the same problems.
#[test]
fn validate_with_and_without_source_reports_the_same_codes() {
    let mut failures = Vec::new();
    for h in HITS {
        let src = mutate(base(h.game), h.edits);
        let Ok(program) = rs_dsl::parse(&src) else {
            continue;
        };
        let mut a: Vec<String> = rs_dsl::validate(&program, Some(&src))
            .iter()
            .map(code)
            .collect();
        let mut b: Vec<String> = rs_dsl::validate(&program, None).iter().map(code).collect();
        a.sort();
        b.sort();
        if a != b {
            failures.push(format!("{}: with source {a:?}, without {b:?}", h.id));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// spec sections 13.1 and 13.2: an empty section written over two lines and
// an absent section give equal ASTs (both `[]`; the formatter removes empty
// sections), and validation runs on the AST, so both must give the same
// codes. Today an empty `end` is E2019 and an absent one E2001; an empty
// `actions` gives no E2001 at all.
#[test]
fn an_empty_section_and_an_absent_section_validate_alike() {
    let pairs: &[(&str, Edits, Edits)] = &[
        (
            "nim",
            &[(77, "-"), (78, "-"), (79, "-"), (80, "-"), (81, "-")],
            &[
                (76, "-"),
                (77, "-"),
                (78, "-"),
                (79, "-"),
                (80, "-"),
                (81, "-"),
                (82, "-"),
            ],
        ),
        (
            "nim",
            &[
                (67, "-"),
                (68, "-"),
                (69, "-"),
                (70, "-"),
                (71, "-"),
                (72, "-"),
                (73, "-"),
            ],
            &[
                (66, "-"),
                (67, "-"),
                (68, "-"),
                (69, "-"),
                (70, "-"),
                (71, "-"),
                (72, "-"),
                (73, "-"),
                (74, "-"),
            ],
        ),
    ];
    for (game, empty, absent) in pairs {
        let a = mutate(base(game), empty);
        let b = mutate(base(game), absent);
        let pa = rs_dsl::parse(&a).expect("empty section parses");
        let pb = rs_dsl::parse(&b).expect("absent section parses");
        let strip = |p: &rs_dsl::Program| {
            let mut v = serde_json::to_value(p).unwrap_or_default();
            fn rm(v: &mut serde_json::Value) {
                match v {
                    serde_json::Value::Object(m) => {
                        m.remove("span");
                        m.values_mut().for_each(rm);
                    }
                    serde_json::Value::Array(a) => a.iter_mut().for_each(rm),
                    _ => {}
                }
            }
            rm(&mut v);
            v
        };
        assert_eq!(strip(&pa), strip(&pb), "the two ASTs differ");
        let mut ca = codes(&rs_dsl::check(&a));
        let mut cb = codes(&rs_dsl::check(&b));
        ca.sort();
        cb.sort();
        assert_eq!(
            ca,
            cb,
            "empty vs absent section:\n{}\n---\n{}",
            dump(&a, &rs_dsl::check(&a)),
            dump(&b, &rs_dsl::check(&b))
        );
    }
}

// spec 3.1, brief section 6: BOM and CRLF change no code, line or column.
#[test]
fn bom_and_crlf_do_not_move_diagnostics() {
    for h in HITS {
        let src = mutate(base(h.game), h.edits);
        let plain = rs_dsl::check(&src);
        let crlf = rs_dsl::check(&src.replace('\n', "\r\n"));
        let bom = rs_dsl::check_bytes(format!("\u{feff}{src}").as_bytes());
        let key = |r: &Report| -> Vec<(String, Span)> {
            r.diagnostics.iter().map(|d| (code(d), d.span)).collect()
        };
        assert_eq!(key(&plain), key(&crlf), "{} with CRLF", h.id);
        assert_eq!(key(&plain), key(&bom), "{} with BOM", h.id);
    }
}

// N-1: the same input gives the same report.
#[test]
fn check_is_deterministic() {
    for h in HITS {
        let src = mutate(base(h.game), h.edits);
        let a = format!("{:?}", rs_dsl::check(&src).diagnostics);
        let b = format!("{:?}", rs_dsl::check(&src).diagnostics);
        assert_eq!(a, b, "{}", h.id);
    }
}

// Brief section 5 ("Limit"): at most MAX_ERRORS errors are collected, and
// `truncated` says so.
#[test]
fn at_most_100_errors_are_collected() {
    let many: Vec<String> = (0..150)
        .map(|i| format!("  invariant i{i}: unknown{i} == 0"))
        .collect();
    let src = mutate(nim(), &[(86, &format!("+{}", many.join("\n")))]);
    let r = rs_dsl::check(&src);
    assert_eq!(r.errors(), rs_dsl::MAX_ERRORS, "{}", r.errors());
    assert!(r.truncated);
    let few: Vec<String> = (0..99)
        .map(|i| format!("  invariant i{i}: unknown{i} == 0"))
        .collect();
    let src = mutate(nim(), &[(86, &format!("+{}", few.join("\n")))]);
    let r = rs_dsl::check(&src);
    assert_eq!(r.errors(), 99);
    assert!(!r.truncated);
    // `arrange` is idempotent.
    let mut d = rs_dsl::check(&src).diagnostics;
    let once = d.clone();
    rs_dsl::arrange(&mut d);
    assert_eq!(format!("{d:?}"), format!("{once:?}"));
}

// Brief section 2 and 8: `valid`, the stages and the counts of a report.
#[test]
fn report_fields() {
    let r = rs_dsl::check(nim());
    assert!(r.valid());
    assert_eq!((r.errors(), r.warnings()), (0, 1));
    assert_eq!(r.dsl, Some(0));
    assert_eq!(r.game.as_deref(), Some("nim"));
    assert_eq!(
        (r.parse, r.validate),
        (rs_dsl::Stage::Passed, rs_dsl::Stage::Passed)
    );
    let c = r.counts.clone().expect("counts");
    assert_eq!(
        (
            c.params,
            c.enums,
            c.component_kinds,
            c.zones,
            c.steps,
            c.actions,
            c.conditions,
            c.invariants,
            c.goals,
            c.assumptions
        ),
        (4, 1, 1, 3, 1, 1, 1, 1, 2, 1)
    );
    let r = rs_dsl::check(&mutate(
        nim(),
        &[(69, "=    require { count(heap(which)) = amount }")],
    ));
    assert_eq!(
        (r.parse, r.validate),
        (rs_dsl::Stage::Failed, rs_dsl::Stage::Skipped)
    );
    assert!(r.counts.is_none() && r.program.is_none() && !r.valid());
    let r = rs_dsl::check(&mutate(nim(), &[(62, "=    choose: tkae")]));
    assert_eq!(
        (r.parse, r.validate),
        (rs_dsl::Stage::Passed, rs_dsl::Stage::Failed)
    );
    for (text, dsl) in [
        ("dsl 1\n", Some(1)),
        ("dsl 01\n", Some(1)),
        ("dsl 0.1\n", None),
        ("dsl x\n", None),
    ] {
        let r = rs_dsl::check(text);
        assert_eq!(codes(&r), ["E1001"], "{text:?}");
        assert_eq!(r.dsl, dsl, "{text:?}");
    }
}

// Found by the differential test (us104_t_diff.rs). spec 3.7 and 8.5: `turns`
// and `actor` are predeclared names, so a call of one of them is not an
// unknown name: `E2002` with "not declared" and help "declare `turns`"
// sends the designer to an `E2006`. An enum value called the same way is
// already E2008 "... is not a function".
#[test]
fn calling_a_predeclared_value_is_not_an_unknown_name() {
    for callee in ["turns", "actor"] {
        let src = mutate(
            nim(),
            &[(69, &format!("=    require {{ seat({callee}(which)) > 0 }}"))],
        );
        let r = rs_dsl::check(&src);
        assert!(
            !codes(&r).contains(&"E2002".to_owned()),
            "{}",
            dump(&src, &r)
        );
        assert!(r.errors() >= 1, "{}", dump(&src, &r));
    }
}

// Found by the differential test. D-6 "odwolania do nieistniejacych
// elementow": an unknown name inside the arguments of a call is reported
// even when the callee itself is wrong (a local called as a function, or
// a function with the wrong number of arguments).
#[test]
fn unknown_names_in_the_arguments_of_a_wrong_call_are_reported() {
    for line in [
        "=    require { which(zz) }",
        "=    require { seat(which, zz) > 0 }",
        "=    require { all(count(heap(h)) == 0 for heap in heap_name) }",
    ] {
        let src = mutate(nim(), &[(69, line)]);
        let r = rs_dsl::check(&src);
        let found = r
            .diagnostics
            .iter()
            .any(|d| code(d) == "E2002" && ["zz", "h"].contains(&marked(&src, d.span).as_str()));
        assert!(found, "{line}:\n{}", dump(&src, &r));
    }
}
