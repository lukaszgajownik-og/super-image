#!/usr/bin/env python3
# US-104 D-6 (tester): mutations of the Nim and War examples for the
# differential test of the validator in us104_t_diff.rs.
#
# Every mutation is one splice of the original file (byte offsets):
#   - "typo":    one identifier of the code gets an `x` appended;
#   - "swap":    one identifier is replaced by another name of the game
#                (a zone, a param, an enum value, an action, a local, ...);
#   - "delete":  one line is deleted;
#   - "insert":  one line from SNIPPETS is inserted after a line;
#   - "curated": the hand-written mutations of CURATED.
# The independent parser of tests/spec/ (US-101) parses the mutated file; if
# it parses, the independent validator `validate_us104` of
# tests/spec/rsm_validate.py (written by the US-104 tester from the spec,
# without reading rs-dsl) lists its diagnostic codes. The Rust test replays
# every case against rs_dsl::check and compares the sets of codes, both
# restricted to US104_COVERED.
#
# Regenerate (deterministic, standard library only):
#   python3 -I crates/rs-dsl/tests/us104_t_diff.py

import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, os.path.join(ROOT, "tests", "spec"))
sys.dont_write_bytecode = True

from rsm_lexer import KEYWORDS, PROPERTY_KEYS, DslError  # noqa: E402
from rsm_parser import parse_with_us207  # noqa: E402
from rsm_validate import US104_COVERED, validate_us104  # noqa: E402

GAMES = {
    "nim": os.path.join(ROOT, "games", "nim", "nim.rsm"),
    "war": os.path.join(ROOT, "games", "war", "war.rsm"),
}
OUT = os.path.join(HERE, "data", "us104_t_diff.json")

SWAP_TO = {
    "nim": ["supply", "taken", "heap", "left", "max_take", "heap_name", "stone", "take", "which", "amount",
            "actor", "players", "turns", "main", "h"],
    "war": ["box", "pile", "battle", "clubs", "suit", "max_turns", "playing_card", "flip", "mine", "theirs",
            "p", "actor", "players", "turns", "player"],
}

# (line after which to insert, text). Lines of the original file.
SNIPPETS = {
    "nim": [
        (21, "  param unused_p: int 1 to 2 = 1"),
        (21, "  param bad_p: int 5 to 1 = 3"),
        (21, "  param bad_d: int 1 to 5 = 7"),
        (30, "  enum color { red, blue }"),
        (30, "  counter round: int 0 to 10 = 0"),
        (30, "  counter bad_c: int 0 to 10 = 11"),
        (30, "  counter score per player: int 0 to 100 = 0"),
        (30, "  counter by_zone per taken: int 0 to 1 = 0"),
        (36, "  token pebble { start: heap(left) }"),
        (36, "  token pebble { start: supply }"),
        (36, "  token many {\n    copies: 2_000_000\n    start: supply\n  }"),
        (36, "  token neg {\n    copies: max_take - 4\n    start: supply\n  }"),
        (37, "\nboard {\n  graph map {\n    node city { c1, c2 }\n    edge road {\n      c1_c1: c1, c1\n    }\n  }\n}"),
        (37, "\nboard {\n  grid field {\n    cell square\n    width: max_take - 3\n    height: 2\n  }\n}"),
        (47, "  zone discard { visibility: public }"),
        (47, "  zone hand per player { visibility: owner }"),
        (47, "  zone hand per player { visibility: hidden }"),
        (47, "  zone mine per heap_name { visibility: owner }"),
        (53, "  move 0 from supply to bottom of taken"),
        (53, "  deal 0 from supply to taken"),
        (53, "  shuffle supply"),
        (53, "  max_take = 2"),
        (61, "    @assume A1 \"Again.\""),
        (61, "    @assume A2 \"Another.\""),
        (62, "    choose: take, take"),
        (68, "    require { false }"),
        (68, "    require { max_take > 20 }"),
        (68, "    require { max_take > 2 }"),
        (68, "    cost {\n      shuffle supply\n    }"),
        (68, "    cost {\n      let z = 1\n    }"),
        (68, "    cost {\n      move 0 from supply to taken\n    }"),
        (71, "      which = left"),
        (73, "  action pass {\n    effect {\n      move 0 from supply to taken\n    }\n  }"),
        (73, "  action huge(a: int 1 to 300, b: int 1 to 300) {\n    effect {\n      move 0 from supply to taken\n    }\n  }"),
        (74, "\ntriggers {\n  trigger t {\n    on: emptied(heap)\n    effect {\n      move 0 from supply to taken\n    }\n  }\n}"),
        (74, "\ntriggers {\n  trigger t {\n    on: emptied(heap(left))\n    effect {\n      move 0 from supply to taken\n    }\n  }\n}"),
        (74, "\ntriggers {\n  trigger t per heap_name {\n    on: emptied(heap(heap_name))\n    effect {\n      move 0 from supply to taken\n    }\n  }\n}"),
        (81, "    outcome: by_score"),
        (82, "\nscoring {\n  rank_by: max_take\n}"),
    ],
    "war": [
        (11, "  param unused_p: int 1 to 2 = 1"),
        (23, "  counter score per player: int 0 to 100 = 0"),
        (23, "  counter round: int 0 to 10 = 0"),
        (23, "  token chip { start: box }"),
        (36, "    ordered: false"),
        (44, "  zone discard { visibility: public }"),
        (48, "  deal all from box to battle(1)"),
        (49, "  deal all from pile(1) to pile"),
        (62, "      let battle_n = 1"),
        (62, "      let battle = 1"),
        (67, "      mine = 3"),
        (77, "        @assume A1 \"Again.\""),
        (83, "  action redeal {\n    effect {\n      deal all from pile(actor) to pile\n    }\n  }"),
        (98, "\nscoring {\n  rank_by: max_turns\n}"),
    ],
}

# Hand-written mutations: (game, {line: new text}). The same ones as the
# table in us104_t_codes.rs, so that each code has a case in both.
CURATED = [
    ("nim", {71: "      move amount from heap(which) to taknen"}),
    ("nim", {62: "    choose: tkae"}),
    ("nim", {68: "  action take(which: heapname, amount: int 1 to max_take) {"}),
    ("nim", {47: "  zone heap_name { visibility: public }"}),
    ("nim", {21: "  param count: int 1 to 20 = 3"}),
    ("nim", {44: "  zone heap per heap_name { visibility: owner }"}),
    ("nim", {86: "  invariant supply_empty_after_setup: seat(actor) == 1"}),
    ("nim", {34: "    copies: count(taken)"}),
    ("nim", {21: "  param max_take: int 5 to 1 = 3"}),
    ("nim", {21: "  param max_take: int 1 to 20 = 30"}),
    ("nim", {68: "  action take(which: heap_name, amount: int max_take to 1) {"}),
    ("nim", {71: "      move amount from heap(which) to bottom of taken"}),
    ("nim", {25: "  count: 0"}),
    ("nim", {25: "  count: 3 to 2"}),
    ("nim", {25: "  count: 1 to 64"}),
    ("nim", {34: "    copies: 2_000_000"}),
    ("nim", {34: "    copies: 1_048_576"}),
    ("nim", {34: "    copies: 0 - 2"}),
    ("nim", {68: "  action take(which: heap_name, amount: int 1 to 30_000) {"}),
    ("nim", {47: "  zone taken per max_take { visibility: public }"}),
    ("nim", {53: "  deal 0 from supply to taken"}),
    ("nim", {62: "    choose: take, take"}),
    ("nim", {69: "    require { false }"}),
    ("war", {95: "    when: turns >= max_turn"}),
    ("war", {43: "    ordered: false"}),
    ("war", {34: "  zone piles per player {"}),
    ("war", {30: "    ordered: false"}),
    ("war", {23: "  card playing_card(rank: int 2 to 14, suit: suit) { start: pile }"}),
    ("war", {96: "    outcome: by_score"}),
    ("war", {35: "    visibility: owner"}),
]

TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|//.*$|[a-z_][a-z0-9_]*', re.M)


def ident_spans(text):
    """Byte spans of the identifiers in code (not in comments, strings or
    `@assume` lines), keywords and property keys excluded."""
    out = []
    offset = 0
    for line in text.split("\n"):
        stripped = line.lstrip()
        if not stripped.startswith("@") and not stripped.startswith("dsl "):
            for m in TOKEN.finditer(line):
                w = m.group(0)
                if w.startswith('"') or w.startswith("/"):
                    continue
                if w in KEYWORDS or (w in PROPERTY_KEYS and line[m.end():].lstrip().startswith(":")):
                    continue
                if w in ("seats", "public", "owner", "hidden", "win", "lose", "draw", "by_score", "emptied"):
                    continue
                out.append((offset + len(line[:m.start()].encode()), offset + len(line[:m.end()].encode()), w))
        offset += len(line.encode()) + 1
    return out


def line_offsets(data):
    offs = [0]
    for i, b in enumerate(data):
        if b == 0x0A:
            offs.append(i + 1)
    return offs


def judge(data):
    try:
        ast, us207 = parse_with_us207(data)
    except DslError:  # the header check raises before parsing
        return {"parses": False}
    if isinstance(ast, DslError):
        return {"parses": False}
    if us207:
        return None
    codes = sorted({c for c, _ in validate_us104(ast)} & US104_COVERED)
    return {"parses": True, "codes": codes}


def main():
    cases = []
    for game, path in GAMES.items():
        data = open(path, "rb").read()
        text = data.decode()
        offs = line_offsets(data)
        muts = []
        for s, e, w in ident_spans(text):
            muts.append(("typo", s, e, w + "x"))
            for other in SWAP_TO[game]:
                if other != w:
                    muts.append(("swap", s, e, other))
        for i in range(len(offs) - 1):
            if data[offs[i]:offs[i + 1]].strip():
                muts.append(("delete", offs[i], offs[i + 1], ""))
        for after, snippet in SNIPPETS[game]:
            muts.append(("insert", offs[after], offs[after], snippet + "\n"))
        for g, edits in CURATED:
            if g != game:
                continue
            # Several line edits as one splice from the first to the last line.
            lines = sorted(edits)
            lo, hi = lines[0], lines[-1]
            new = []
            for n in range(lo, hi + 1):
                new.append(edits.get(n, text.split("\n")[n - 1]))
            muts.append(("curated", offs[lo - 1], offs[hi] - 1, "\n".join(new)))
        seen = set()
        for op, s, e, rep in muts:
            mutated = data[:s] + rep.encode() + data[e:]
            if mutated in seen:
                continue
            seen.add(mutated)
            verdict = judge(mutated)
            if verdict is None:
                continue
            case = {"game": game, "op": op, "start": s, "end": e, "replacement": rep}
            case.update(verdict)
            cases.append(case)
    doc = {
        "about": "US-104 tester: mutations of games/*.rsm judged by tests/spec/rsm_validate.py "
                 "(validate_us104). Regenerate with python3 -I crates/rs-dsl/tests/us104_t_diff.py",
        "covered": sorted(US104_COVERED),
        "cases": cases,
    }
    text = json.dumps(doc, sort_keys=True, separators=(",", ":")) + "\n"
    if "--check" in sys.argv:
        old = open(OUT, encoding="utf-8").read()
        if old != text:
            sys.exit("data/us104_t_diff.json is stale; regenerate it")
        return
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("%d cases, %d that parse" % (len(cases), sum(c["parses"] for c in cases)))


if __name__ == "__main__":
    main()
