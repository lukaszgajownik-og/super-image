#!/usr/bin/env python3
# US-101 D-1 - D-4 D-8 - D-11: independent consistency check of the DSL v0
# specification (docs/dsl-spec.md) and its examples (games/nim/nim.rsm,
# games/war/war.rsm), until the real parser and engine exist (US-102,
# US-106). Written from the spec only.
#
# US-207 D-1 D-3 D-11 N-1: also the constructs added for Ticket to Ride:
# the sketch of section 17.2, the new grammar, codes, keyword lists, the
# graph functions of section 8.7 and the list of needs in section 18.1.
#
# Run from anywhere:   python3 -I tests/spec/check_spec.py [-v] [-k NAME]
# Exit code 0 when every check passes, 1 otherwise. Standard library only.

import json
import os
import re
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)  # `python3 -I` does not add the script directory
sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout

from rsm_ebnf import Grammar  # noqa: E402
from rsm_engine import Engine, RuleError, action_text, floor_div, floor_mod, I64_MIN, I64_MAX  # noqa: E402
from rsm_lexer import CONTEXTUAL_VALUES, KEYWORDS, PREDECLARED, PROPERTY_KEYS, DslError, lex  # noqa: E402
from rsm_parser import parse, parse_with_lost_trivia, strip_trivia  # noqa: E402
from rsm_rng import MASK, SplitMix64, Xoshiro256StarStar, mix64, rules_stream  # noqa: E402
from rsm_validate import global_names, validate, zone_kinds  # noqa: E402
import spec_cases  # noqa: E402
import war_hand  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
SPEC_PATH = os.path.join(ROOT, "docs", "dsl-spec.md")
NIM_PATH = os.path.join(ROOT, "games", "nim", "nim.rsm")
WAR_PATH = os.path.join(ROOT, "games", "war", "war.rsm")
US004_PATH = os.path.join(ROOT, "docs", "ux", "US-004.md")
TTR_PATH = os.path.join(ROOT, "docs", "games", "ticket-to-ride.md")


def read(path, mode="r"):
    if "b" in mode:
        with open(path, mode) as f:
            return f.read()
    with open(path, mode, encoding="utf-8") as f:
        return f.read()


SPEC = read(SPEC_PATH)
NIM = read(NIM_PATH, "rb")
WAR = read(WAR_PATH, "rb")
GRAMMAR = Grammar(SPEC)


SKETCH_PATH = os.path.join(ROOT, "games", "rail-sketch", "rail_sketch.rsm")


def _quoted_sketch():
    """US-207: the only ```text block of section 17.2, which quotes the file."""
    sec = SPEC.split("\n### 17.2 ", 1)[1].split("\n### 17.3 ", 1)[0]
    blocks = re.findall(r"```text\n(.*?)```", sec, flags=re.S)
    return blocks[0].encode() if len(blocks) == 1 else b""


SKETCH = read(SKETCH_PATH, "rb")

CHECKS = []


def check(fn):
    CHECKS.append(fn)
    return fn


class Fail(Exception):
    pass


def expect(cond, msg):
    if not cond:
        raise Fail(msg)


def section(number):
    """Text of the section with this number (`11.5`, `15`)."""
    level = "#" * (2 + number.count("."))
    m = re.search(r"^%s %s\.? [^\n]*\n" % (level, re.escape(number)), SPEC, flags=re.M)
    if not m:
        raise Fail("spec has no section %s" % number)
    rest = SPEC[m.end():]
    stop = re.search(r"^#{2,%d} " % len(level), rest, flags=re.M)
    return rest[: stop.start()] if stop else rest


def code_blocks(text=None):
    """[(heading, lang, body, line)] for every fenced block."""
    text = SPEC if text is None else text
    out = []
    lines = text.split("\n")
    heading = ""
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("#"):
            heading = line
        m = re.match(r"^(\s*)```(\w*)\s*$", line)
        if m:
            indent = len(m.group(1))
            j = i + 1
            while not re.match(r"^\s*```\s*$", lines[j]):
                j += 1
            body = "\n".join(l[indent:] for l in lines[i + 1 : j]) + "\n"
            out.append((heading, m.group(2), body, i + 1))
            i = j
        i += 1
    return out


def indent(text, n=2):
    return "".join((" " * n + l) if l.strip() else l for l in text.splitlines(True))


# ---------------------------------------------------------------------------
# 1. Lexicon: keywords, predeclared names, property keys, punctuation.
# ---------------------------------------------------------------------------

def spec_word_block(after):
    sec = section("3.7")
    blocks = re.findall(r"```text\n(.*?)```", sec, flags=re.S)
    return blocks[after].split()


@check
def keywords_list_matches_count_and_grammar():
    words = spec_word_block(0)
    m = re.search(r"There are (\d+):", section("3.7"))
    expect(m, "3.7 does not state the number of keywords")
    expect(len(words) == int(m.group(1)), "3.7 says %s keywords, lists %d" % (m.group(1), len(words)))
    expect(len(set(words)) == len(words), "3.7 lists a keyword twice")
    expect(set(words) == KEYWORDS, "lexer keywords differ from 3.7: %s" % sorted(set(words) ^ KEYWORDS))
    alpha = {t for t in GRAMMAR.terminals() if re.match(r"[a-z_]+$", t)}
    unused = sorted(set(words) - alpha)
    expect(not unused, "keywords that no grammar rule uses: %s" % unused)
    stray = sorted(alpha - set(words) - PROPERTY_KEYS)
    expect(not stray, "grammar words that are neither keywords nor property keys: %s" % stray)


@check
def predeclared_names_are_identifiers_not_keywords():
    words = spec_word_block(1)
    expect(set(words) == PREDECLARED, "predeclared names differ: %s" % sorted(set(words) ^ PREDECLARED))
    expect(not (set(words) & KEYWORDS), "predeclared names that are keywords: %s" % sorted(set(words) & KEYWORDS))
    for w in words:
        expect(re.match(r"[a-z][a-z0-9_]*$", w), "predeclared `%s` is not an identifier" % w)


@check
def contextual_values_are_listed_and_free():
    # US-207 D-1: section 3.7 lists the contextual values and the property
    # each belongs to; they are neither keywords nor predeclared names.
    words = spec_word_block(2)
    allv = set().union(*CONTEXTUAL_VALUES.values())
    expect(set(words) == allv, "contextual values differ from 3.7: %s" % sorted(set(words) ^ allv))
    expect(not (allv & KEYWORDS) and not (allv & PREDECLARED),
           "contextual values that are reserved: %s" % sorted(allv & (KEYWORDS | PREDECLARED)))
    para = re.search(r"\*\*Contextual values\*\* are identifiers.*?\n", section("3.7")).group(0)
    for prop, values in CONTEXTUAL_VALUES.items():
        m = re.search(r"((?:`[a-z_]+`(?:, | and )?)+) after `%s:`" % prop, para)
        expect(m, "3.7 does not say which values follow `%s:`" % prop)
        expect(set(re.findall(r"`([a-z_]+)`", m.group(1))) == values, "3.7 values of `%s:`: %s" % (prop, m.group(1)))
    # Section 3.7: an action `draw` and a counter `owner` are valid names now.
    text = spec_cases.base().replace("step main { choose: act }", "step main { choose: draw }") \
        .replace("action act {", "action draw {").replace("counter score per player", "counter owner per player") \
        .replace("score(actor) += 1", "owner(actor) += 1")
    errors = validate(parse(text.encode()))
    expect(not [e for e in errors if e[0] in ("E2006", "E2007")], "contextual values as names: %s" % errors)


@check
def property_keys_agree_between_3_7_4_1_and_grammar():
    k37 = set(re.findall(r"`([a-z_]+)`", re.search(r"\*\*Property keys\*\* are contextual.*?\)", section("3.7"), flags=re.S).group(0)))
    k41 = set(re.findall(r'"([a-z_]+)"', re.search(r"Quoted property keys \((.*?)\)", section("4.1"), flags=re.S).group(1)))
    alpha = {t for t in GRAMMAR.terminals() if re.match(r"[a-z_]+$", t)} - KEYWORDS
    expect(k37 == k41, "3.7 and 4.1 list different property keys: %s" % sorted(k37 ^ k41))
    expect(k41 == alpha, "4.1 property keys differ from the grammar's non-keyword words: %s" % sorted(k41 ^ alpha))
    expect(k41 == PROPERTY_KEYS, "lexer property keys differ: %s" % sorted(k41 ^ PROPERTY_KEYS))
    clash = sorted(k41 & KEYWORDS)
    expect(not clash, "property keys that are keywords: %s" % clash)


@check
def punctuation_list_matches_grammar():
    listed = set(re.findall(r"```text\n(.*?)```", section("3.9"), flags=re.S)[0].split())
    used = {t for t in GRAMMAR.terminals() if not re.match(r"[a-z_]+$", t)}
    expect(used <= listed, "grammar punctuation missing from 3.9: %s" % sorted(used - listed))
    expect(listed - used <= {"@"}, "3.9 punctuation the grammar never uses: %s" % sorted(listed - used - {"@"}))


# ---------------------------------------------------------------------------
# 2. Grammar (section 4) as text.
# ---------------------------------------------------------------------------

@check
def grammar_is_closed():
    expect(not GRAMMAR.undefined(), "rules used but not defined: %s" % GRAMMAR.undefined())
    expect(not GRAMMAR.unreachable(), "rules not reachable from `file`: %s" % GRAMMAR.unreachable())
    table = set(re.findall(r"^\| `([A-Z]+)`(?:, `([A-Z]+)`)? \|", section("4.1"), flags=re.M))
    classes = {c for pair in table for c in pair if c}
    expect(GRAMMAR.classes() <= classes, "token classes used but not in the 4.1 table: %s" % sorted(GRAMMAR.classes() - classes))
    expect(classes <= GRAMMAR.classes(), "token classes in 4.1 that no rule uses: %s" % sorted(classes - GRAMMAR.classes()))


@check
def declarations_for_doc_are_grammar_rules():
    m = re.search(r"Declarations, for the purpose of `DOC`.*?: (.*?)\.\n", section("4.2"), flags=re.S)
    names = re.findall(r"`([a-z_]+)`", m.group(1))
    missing = [n for n in names if n not in GRAMMAR.rules]
    expect(not missing, "4.2 names declarations that are not rules: %s" % missing)


# ---------------------------------------------------------------------------
# 3. The two examples.
# ---------------------------------------------------------------------------

def layout_problems(text):
    """Section 3.10, the parts that can be checked line by line."""
    problems = []
    lines = text.split("\n")
    if lines[-1] != "":
        problems.append("no final newline")
    lines = lines[:-1]
    if lines[0] != "dsl 0" or (len(lines) > 1 and lines[1] != ""):
        problems.append("header is not `dsl 0` followed by one blank line")
    depth = 0
    for n, line in enumerate(lines, start=1):
        code = re.sub(r'"(?:[^"\\]|\\.)*"', '""', line)
        code = code.split("//")[0]
        opens = code.count("{") + code.count("(")
        closes = code.count("}") + code.count(")")
        lead = len(re.match(r"^[})]*", code.strip()).group(0))
        want = 2 * (depth - lead)
        if line.strip() and len(line) - len(line.lstrip(" ")) != want:
            problems.append("line %d: indentation %d, expected %d" % (n, len(line) - len(line.lstrip(" ")), want))
        if line != line.rstrip():
            problems.append("line %d: trailing whitespace" % n)
        if len(line) > 100:
            problems.append("line %d: longer than 100 columns" % n)
        depth += opens - closes
        if line == "" and n > 1 and lines[n - 2] == "":
            problems.append("line %d: two blank lines" % n)
        if line == "" and n > 1 and lines[n - 2].rstrip().endswith("{"):
            problems.append("line %d: blank line after `{`" % n)
        if line == "" and n < len(lines) and lines[n].strip().startswith("}"):
            problems.append("line %d: blank line before `}`" % n)
    # one-line blocks (3.10)
    statement_openers = re.compile(r"^\s*(setup|cost|effect|final|if\b.*|\}?\s*else\b.*|for\b.*|procedure\b.*) \{$")
    for n, line in enumerate(lines):
        if not line.rstrip().endswith("{"):
            continue
        ind = len(line) - len(line.lstrip())
        j = n + 1
        while j < len(lines) and not (lines[j].strip().startswith("}") and len(lines[j]) - len(lines[j].lstrip()) == ind):
            j += 1
        body = lines[n + 1 : j]
        is_section = ind == 0
        is_statement = bool(statement_openers.match(line.rstrip()))
        if is_section or is_statement or len(body) != 1:
            continue
        item = body[0].strip()
        if item.startswith(("///", "@", "//")) or item.endswith("{") or item.endswith(",") or "//" in item:
            continue
        joined = line.rstrip() + " " + item + " }"
        if len(joined) <= 100:
            problems.append("line %d: block with one plain item should be one line: `%s`" % (n + 1, joined.strip()))
    for n, line in enumerate(lines, start=1):
        m = re.match(r"^\s*(setup|cost|effect|final|if|for|else|procedure)\b.*\{ .* \}$", line)
        if m:
            problems.append("line %d: statement block on one line" % n)
    return problems


def spacing_problems(data):
    """Section 3.10 spacing between tokens of one line."""
    tokens, _ = lex(data)
    problems = []
    no_space_after = {"(", "."}
    no_space_before = {")", ",", ":", "."}
    for a, b in zip(tokens, tokens[1:]):
        if a.kind in ("NL", "DOC", "ANNOTATION") or b.kind in ("NL", "EOF") or a.line != b.line:
            continue
        gap = b.col - (a.col + len(a.text))
        if a.text in no_space_after and a.kind == "PUNCT":
            want = 0
        elif b.kind == "PUNCT" and b.text in no_space_before:
            want = 0
        elif b.kind == "PUNCT" and b.text == "(" and (a.kind == "IDENT" or (a.kind == "KW" and a.text == "all")):
            want = 0
        else:
            want = 1
        if a.kind == "PUNCT" and a.text == "-":
            prev = tokens[tokens.index(a) - 1]
            unary = prev.kind in ("PUNCT", "KW", "NL") and prev.text not in (")",)
            if unary:
                want = 0
        if gap != want:
            problems.append("line %d col %d: %d spaces between `%s` and `%s`, expected %d" % (a.line, a.col, gap, a.text, b.text, want))
    return problems


@check
def nim_lexes_parses_and_is_in_the_grammar():
    tokens, _ = lex(NIM)
    expect(GRAMMAR.accepts(tokens, KEYWORDS), "the EBNF of section 4 rejects games/nim/nim.rsm")
    parse(NIM)


@check
def war_lexes_parses_and_is_in_the_grammar():
    tokens, _ = lex(WAR)
    expect(GRAMMAR.accepts(tokens, KEYWORDS), "the EBNF of section 4 rejects games/war/war.rsm")
    parse(WAR)


@check
def section_17_2_quotes_the_sketch_file():
    # US-207 (fix round): the example lives in games/ and the spec quotes it.
    expect(_quoted_sketch() == SKETCH, "section 17.2 differs from games/rail-sketch/rail_sketch.rsm")
    expect("(../games/rail-sketch/rail_sketch.rsm)" in section("17.2"), "section 17.2 does not link the file")


@check
def sketch_lexes_parses_and_is_in_the_grammar():
    # US-207 D-1 D-11: the sketch of section 17.2 uses every new construct.
    expect(SKETCH, "section 17.2 has no single ```text block")
    tokens, _ = lex(SKETCH)
    expect(GRAMMAR.accepts(tokens, KEYWORDS), "the EBNF of section 4 rejects the sketch of section 17.2")
    ast = parse(SKETCH)
    nodes = set()
    walk = [ast]
    while walk:
        x = walk.pop()
        if isinstance(x, dict):
            if "node" in x:
                nodes.add(x["node"])
            walk.extend(x.values())
        elif isinstance(x, list):
            walk.extend(x)
    for n in ("table", "row", "face", "edge", "procedure", "do", "move_one", "comprehension"):
        expect(n in nodes, "the sketch has no `%s` node" % n)
    steps = ast["turn"]["steps"]
    expect(any(s["when"] for s in steps) and any(s["repeat"] for s in steps) and any(s["otherwise"] for s in steps),
           "the sketch does not use `when:`, `repeat:` and `otherwise:`")
    expect(any(t["on"]["event"] == "turn_end" for t in ast["triggers"]), "the sketch has no `turn_end` trigger")
    callees = set()

    def f(e):
        if e["node"] in ("call", "comprehension"):
            callees.add(e["callee"])
        if e["node"] == "move" and e["pattern"] is not None:
            callees.add("pattern")
        if e["node"] == "comprehension" and e["filter"] is not None:
            callees.add("filter")
    from rsm_validate import walk_expr
    walk_expr(ast, f)
    for c in ("at", "parallel", "connected", "longest_trail", "track_points", "pattern", "filter", "count"):
        expect(c in callees, "the sketch does not use `%s`" % c)


@check
def sketch_passes_the_static_checks_of_17_3():
    errors = validate(parse(SKETCH))
    expect(not errors, "sketch of section 17.2: %s" % errors)
    kinds = zone_kinds(parse(SKETCH))
    expect(kinds["hand"] == {"train_card"} and kinds["tickets"] == {"ticket"},
           "kinds of the sketch: %s" % kinds)


@check
def examples_are_in_canonical_layout():
    for name, data in (("nim.rsm", NIM), ("war.rsm", WAR), ("sketch of 17.2", SKETCH)):
        problems = layout_problems(data.decode()) + spacing_problems(data)
        expect(not problems, "%s: %s" % (name, "; ".join(problems)))


@check
def examples_follow_section_17_1():
    for name, data in (("nim", NIM), ("war", WAR)):
        ast = parse(data)
        present = [s for s in ("game", "params", "players", "components", "board", "zones", "setup", "turn",
                               "actions", "triggers", "end", "scoring", "invariants", "goals")
                   if ast[s] not in (None, [])]
        expect(present == [s for s in ("game", "params", "players", "components", "zones", "setup", "turn",
                                       "actions", "end", "invariants", "goals")],
               "%s: sections %s, 17.1 says game, params, players, components, zones, setup, turn, actions, end, invariants, goals" % (name, present))
        ids = [a["id"] for a in collect_assumes(ast)] + [a["id"] for _, _, al in parse_with_lost_trivia(data)[1] for a in al]
        expect(len(ids) == len(set(ids)) and ids, "%s: assumption ids %s" % (name, ids))
    kinds = zone_kinds(parse(WAR))
    expect(kinds["battle"] == {"playing_card"}, "kinds(battle) = %s, 17.1 says {playing_card}" % kinds["battle"])
    expect(zone_kinds(parse(NIM))["heap"] == {"stone"}, "Nim heaps must hold only `stone` (9.1)")


def collect_assumes(ast):
    out = []

    def walk(x):
        if isinstance(x, dict):
            if x.get("assume"):
                out.extend(x["assume"])
            for v in x.values():
                walk(v)
        elif isinstance(x, list):
            for v in x:
                walk(v)

    walk(ast)
    return out


@check
def every_annotation_of_the_examples_has_a_place_in_the_ast():
    # 3.5: annotations apply to properties too and are part of the AST;
    # 13.1: trivia are part of AST equality. 13.3 gives no property a
    # trivia field, so `parse(format(x)) == parse(x)` (US-103) cannot keep
    # the `@assume` above Nim's `choose:`.
    for name, data in (("nim.rsm", NIM), ("war.rsm", WAR)):
        _, lost = parse_with_lost_trivia(data)
        expect(not lost, "%s: annotations with no field in the AST of 13.3: %s"
               % (name, ["%s above `%s:` (line %d)" % (a[0]["id"], k, line) for k, line, a in lost]))


@check
def nim_passes_the_static_checks_of_17_1():
    errors = validate(parse(NIM))
    expect(not errors, "games/nim/nim.rsm: %s" % errors)


@check
def war_has_no_duplicate_global_names():
    # Section 6.1: zones and actions share one namespace (E2006).
    errors = [e for e in validate(parse(WAR)) if e[0] == "E2006"]
    expect(not errors, "games/war/war.rsm: %s" % errors)


@check
def war_passes_the_other_static_checks_of_17_1():
    errors = [e for e in validate(parse(WAR)) if e[0] not in ("E2006", "E2007")]
    expect(not errors, "games/war/war.rsm: %s" % errors)


@check
def per_keys_do_not_break_the_no_shadowing_rule():
    # Sections 6.2 / 7.10 / 7.11: a `per K` condition introduces the local
    # name K, and a local name must not equal a global or predeclared name.
    # K is always `player` or the name of a type, so every keyed condition
    # (War `out_of_cards per player`) is E2007 by the letter of 6.2.
    errors = [e for e in validate(parse(WAR)) if e[0] == "E2007"]
    expect(not errors, "games/war/war.rsm: %s" % errors)


@check
def validator_detects_mutations():
    # The checks above are only worth something if the validator can fail.
    nim = NIM.decode()
    cases = [
        ("E2015", nim.replace("  token stone {", "  card chip(colour: heap_name) { start: supply }\n\n  token stone {")),
        ("E2017", nim.replace("  zone taken { visibility: public }", "  zone taken { visibility: public }\n\n  zone spare { visibility: public }")),
        ("E2018", nim.replace("actions {\n", "actions {\n  action wait {\n    effect {\n      move 0 from supply to taken\n    }\n  }\n\n")),
        ("E2016", nim.replace("move amount from heap(which) to taken", "move amount from heap(which) to bottom of taken")),
        ("E2006", nim.replace("zone taken {", "zone take {").replace("to taken", "to take")),
        ("E2012", nim.replace("count(supply) == 0", "count(supply) == 0 and actor == actor")),
    ]
    # US-207 D-6: the new checks of section 14.1, on the sketch.
    sk = SKETCH.decode()
    cases += [
        ("E2015", sk.replace("move 1 train_card(face) from market", "move 1 train_card from market")),
        ("E2040", sk.replace("move 1 train_card(face) from market", "move 1 market(face) from market")),
        ("E2009", sk.replace("count(market, train_card(face)) > 0", "count(market, ticket(face)) > 0")),
        ("E2041", sk.replace("    do restock_deck\n    if count(train_deck) > 0 {\n      move 1 from train_deck to hand(p)",
                             "    do restock_deck\n    do draw_card(p)\n    if count(train_deck) > 0 {\n      move 1 from train_deck to hand(p)")),
        ("E2021", sk.replace("      trains_left(actor) -= route.length\n    }", "      trains_left(actor) -= route.length\n      do refill_market\n    }")),
        ("E2021", sk.replace("        trail_bonus(p) = 1\n", "        trail_bonus(p) = 1\n        do refill_market\n")),
        ("E2012", sk.replace("      move 1 from train_deck to hand(p)", "      move 1 from train_deck to hand(actor)")),
        ("E2042", sk.replace("    2: 3\n    3: 5\n", "    3: 5\n    2: 3\n")),
        ("E2042", sk.replace("    4: 8\n", "")),
        ("E2043", sk.replace("    2: 3\n", "    2, 2: 3\n")),
        ("E2043", sk.replace("ashford, dunmore, 9", "ashford, dunmore")),
        ("E2043", sk.replace("corrin_dunmore: corrin, dunmore, 4, gray", "corrin_dunmore: corrin, dunmore, 4")),
        ("E2044", sk.replace("corrin, dunmore, 5", "ashford, bramble, 3")),
        ("E2045", sk.replace("edge track(length: int 1 to 4, color: color)", "edge track(a: int 1 to 4, color: color)")),
        ("E2046", sk.replace("move at(pending(actor), 3) to tickets(actor)", "move route to tickets(actor)")),
        ("E2047", sk.replace("    when: drawn in 1 to cards_per_draw - 1\n", "")),
        ("E2004", sk.replace("otherwise: pass", "otherwise: wait")),
        ("E2024", sk.replace("otherwise: pass", "otherwise: draw_tickets")),
        ("E2018", sk.replace("    otherwise: pass\n", "")),
        ("E2017", sk.replace("move at(pending(actor), 3) to tickets(actor)", "move at(pending(actor), 3) to discard")
         .replace("move at(pending(actor), 2) to tickets(actor)", "move at(pending(actor), 2) to discard")
         .replace("move at(pending(actor), 1) to tickets(actor)", "move at(pending(actor), 1) to discard")),
        ("E2006", sk.replace("counter drawn:", "counter connected:").replace("drawn", "connected")),
        ("E2002", sk.replace("do refill_market\n  deal", "do refill_market_now\n  deal")),
        ("E2013", sk.replace("table track_points(length: int 1 to 4)", "table track_points(length: int 1 to market_size)")),
        ("E2009", sk.replace("connected(t.a, t.b, r for r in track if", "connected(t.a, t.b, seat(p) for r in track if")),
        ("E2009", sk.replace("if count(market, train_card(locomotive)) >= locomotive_limit {", "if count(r for r in track) >= 3 {")),
        ("E2046", sk.replace("    for p in players {\n      if trail_length(p) > 0",
                             "    for p in players {\n      move p to tickets(p)\n      if trail_length(p) > 0")),
    ]
    for code, text in cases:
        codes = [c for c, _ in validate(parse(text.encode()))]
        expect(code in codes, "mutation for %s not detected, got %s" % (code, codes))


# ---------------------------------------------------------------------------
# 4. Every code block of the spec.
# ---------------------------------------------------------------------------

# (heading prefix, first line) -> how to read the block
MANIFEST = {
    ("## 2.", "dsl 0"): "cheat_sheet",
    ("### 3.2", "dsl 0"): "file",
    ("### 3.5", '@assume A1 "A player may not pass. The rules never mention passing."'): "annotation",
    ("### 3.5", "/// Take 1 to max_take stones from one heap."): "truncated_action",
    ("### 3.7", "dsl game params players components board zones setup turn actions"): "words",
    ("### 3.7", "player actor turns"): "words",
    ("### 3.7", "seats public owner hidden win lose draw by_score emptied turn_end"): "words",
    ("### 3.9", "{ } ( ) , : . = += -= == != < <= > >= + - * / @"): "words",
    ("### 7.1", "/// Nim, normal play. Stones lie in three heaps. On your turn, take"): "section",
    ("### 7.2", "params {"): "section",
    ("### 7.3", "players {"): "section",
    ("#### Enums", "/// The four suits."): "components_items",
    ("#### Tokens", "/// A plain stone. All stones are identical."): "components_items",
    ("#### Counters", "/// Points of each player."): "components_items",
    ("#### Cards with listed faces", "/// A ticket scores its points if its owner connects its two towns."): "components_items",
    ("#### Cards with listed faces", "/// Eight cards of each color, ten locomotives, no gray cards."): "components_items",
    ("#### Tables", "/// Points for claiming a track of each length."): "components_items",
    ("#### Graphs", "board {"): "section",
    ("#### Grids", "board {"): "section",
    ("### 7.6", "zones {"): "section",
    ("### 7.7", "setup {"): "section",
    ("### 7.8", "turn {"): "section",
    ("### 7.9", "actions {"): "section",
    ("### 7.10", "triggers {"): "section",
    ("### 7.11", "end {"): "section",
    ("### 7.12", "scoring {"): "section",
    ("### 7.13", "invariants {"): "section",
    ("### 7.14", "goals {"): "section",
    ("### 7.15", "procedures {"): "section",
    ("### 8.7", "connected(t.a, t.b, r for r in track if claimed_by(r) == seat(p))"): "expressions",
    ("### 8.2", "floor_div(a, b): q = a / b; r = a % b; if r != 0 and (r < 0) != (b < 0) then q = q - 1; return q"): "pseudocode",
    ("### 9.1", "move amount from heap(which) to taken"): "statements",
    ("### 9.1", "move (route.length - locomotives) train_card(face) from hand(actor) to discard"): "statements",
    ("### 9.8", "let first = at(pending(actor), 1)"): "statements",
    ("### 9.8", "move at(pending(actor), 3) to tickets(actor)"): "statements",
    ("### 9.9", "do refill_market"): "statements",
    ("### 9.2", "deal all from box to pile"): "statements",
    ("### 9.4", "let mine = top(battle(actor)).rank"): "statements",
    ("### 9.5", "score(actor) += 3"): "statements",
    ("### 9.6", "if mine > theirs {"): "statements",
    ("### 9.7", "for p in players {"): "statements",
    ("### 11.1", "splitmix64_next(s):"): "pseudocode",
    ("### 11.3", "uniform(k):"): "pseudocode",
    ("### 11.4", "for i from n - 1 down to 1:"): "pseudocode",
    ("### 17.2", "dsl 0"): "file",
}

SECTION_OF_ITEM = [
    (r"game\b", "game"), (r"param\b", "params"), (r"count:", "players"),
    (r"(enum|table|token|card|counter)\b", "components"), (r"(graph|grid)\b", "board"),
    (r"zone\b", "zones"), (r"(order:|step\b)", "turn"), (r"action\b", "actions"),
    (r"procedure\b", "procedures"),
    (r"trigger\b", "triggers"), (r"condition\b", "end"), (r"(final\b|rank_by:)", "scoring"),
    (r"invariant\b", "invariants"), (r"goal\b", "goals"),
    (r"(move|deal|shuffle|let|if|for|do)\b", "setup"),
]
ORDER = ["game", "params", "players", "components", "board", "zones", "setup", "turn",
         "actions", "procedures", "triggers", "end", "scoring", "invariants", "goals"]


def assemble_cheat_sheet(body):
    """Section 2: 'in a file, each fragment sits inside its section block,
    and sections come in the order shown'. Returns (file text, order)."""
    lines = body.split("\n")
    assert lines[0] == "dsl 0"
    items = []  # (section, [lines])
    prefix = []
    cur = None
    for line in lines[1:]:
        if not line.strip() or (line.startswith("//") and not line.startswith("///")):
            continue
        if line.startswith(("///", "@")):
            prefix.append(line)
            continue
        if line[0] in " }":
            cur[1].append(line)
            continue
        sec = next(s for pat, s in SECTION_OF_ITEM if re.match(pat, line))
        if sec == "game":
            cur = (sec, prefix + [line])
        else:
            cur = (sec, [line])
        prefix = [] if sec == "game" else prefix
        items.append(cur)
    order = []
    for sec, _ in items:
        if not order or order[-1] != sec:
            order.append(sec)
    out = ["dsl 0", ""]
    for sec in ORDER:
        mine = [ls for s, ls in items if s == sec]
        if not mine:
            continue
        if sec == "game":
            out.extend(mine[0])
        else:
            out.append(sec + " {")
            for ls in mine:
                out.extend("  " + l for l in ls)
            out.append("}")
        out.append("")
    return "\n".join(out), order


def wrap(kind, body):
    if kind == "file":
        return body
    if kind == "section":
        return "dsl 0\n\n" + body
    if kind == "components_items":
        return "dsl 0\n\ncomponents {\n" + indent(body) + "}\n"
    if kind == "statements":
        return "dsl 0\n\nsetup {\n" + indent(body) + "}\n"
    if kind == "expressions":
        lines = [l for l in body.split("\n") if l.strip()]
        return "dsl 0\n\ninvariants {\n" + "".join("  invariant e%d: %s\n" % (i, l) for i, l in enumerate(lines)) + "}\n"
    if kind == "truncated_action":
        return "dsl 0\n\nactions {\n" + indent(body + "  effect {\n    shuffle deck\n  }\n}\n") + "}\n"
    raise KeyError(kind)


@check
def every_code_block_is_classified():
    for heading, lang, body, line in code_blocks():
        if lang in ("ebnf", "json"):
            continue
        first = body.split("\n")[0].strip()
        key = next((k for k in MANIFEST if heading.startswith(k[0]) and k[1] == first), None)
        expect(key is not None, "line %d (%s): unclassified ```%s block starting %r" % (line, heading, lang, first))


@check
def every_dsl_code_block_parses_and_is_in_the_grammar():
    failures = []
    for heading, lang, body, line in code_blocks():
        if lang in ("ebnf", "json"):
            continue
        first = body.split("\n")[0].strip()
        key = next((k for k in MANIFEST if heading.startswith(k[0]) and k[1] == first), None)
        kind = MANIFEST.get(key)
        if kind in (None, "words", "pseudocode"):
            continue
        try:
            if kind == "annotation":
                toks, _ = lex("dsl 0\n" + body)
                expect([t.kind for t in toks[3:]] == ["ANNOTATION", "NL", "EOF"], "not one annotation line")
                continue
            if kind == "cheat_sheet":
                text, order = assemble_cheat_sheet(body)
                expect(order == [s for s in ORDER if s in order], "cheat sheet sections out of order: %s" % order)
            else:
                text = wrap(kind, body)
            toks, _ = lex(text)
            parse(text)
            if not GRAMMAR.accepts(toks, KEYWORDS):
                raise Fail("the EBNF rejects it")
            if kind in ("section", "file"):
                lp = [p for p in layout_problems(text) if "blank line" not in p] + spacing_problems(text)
                if lp:
                    raise Fail("not canonical: " + "; ".join(lp))
        except (DslError, Fail) as e:
            failures.append("line %d (%s): %s" % (line, heading.strip("# "), e))
    expect(not failures, "\n    ".join(failures))


@check
def parser_and_grammar_agree_on_mutated_examples():
    # Delete, duplicate or swap one token of an example and compare the
    # literal EBNF with the recursive-descent parser. They may differ only
    # where the spec adds a restriction on top of the grammar.
    from rsm_parser import Parser

    restrictions = {"E1012", "E1015", "E1016", "E1017", "E1018", "E1021", "E1022", "E1023", "E1024",
                    "E1025", "E1026", "E1027", "E1028", "E1029", "E1031", "E1033", "E1034", "E1035", "E1036"}
    rng = rules_stream(77)
    bad = []
    for name, data in (("nim", NIM), ("war", WAR), ("sketch", SKETCH)):
        base_tokens, _ = lex(data)
        for _ in range(300):
            toks = list(base_tokens)
            i = 1 + rng.uniform(len(toks) - 2)
            j = 1 + rng.uniform(len(toks) - 2)
            op = rng.uniform(3)
            if op == 0:
                del toks[i]
            elif op == 1:
                toks.insert(i, toks[j])
            else:
                toks[i], toks[j] = toks[j], toks[i]
            if toks[-1].kind != "EOF":
                continue
            accepted = GRAMMAR.accepts(toks, KEYWORDS)
            try:
                Parser(toks).parse_file()
                code = None
            except DslError as e:
                code = e.code
            if (accepted and code is not None and code not in restrictions) or (not accepted and code is None):
                bad.append("%s near line %d: EBNF %s, parser %s" % (name, toks[i].line, "accepts" if accepted else "rejects", code or "accepts"))
    expect(not bad, "; ".join(bad[:5]))


@check
def cheat_sheet_shows_every_keyword():
    body = [b for h, l, b, _ in code_blocks() if h.startswith("## 2.")][0]
    words = set(re.findall(r"[a-z_]+", body))
    missing = sorted(KEYWORDS - words)
    expect(not missing, "keywords missing from the cheat sheet: %s" % missing)


# ---------------------------------------------------------------------------
# 5. Syntax cases from the prose.
# ---------------------------------------------------------------------------

@check
def syntax_cases_give_the_documented_codes():
    failures = []
    for name, where, source, code, ebnf in spec_cases.CASES:
        data = source.encode() if isinstance(source, str) else source
        got = None
        tokens = None
        try:
            tokens, _ = lex(data)
        except DslError as e:
            got = e.code
        if got is None:
            try:
                parse(data)
            except DslError as e:
                got = e.code
        if got != code:
            failures.append("%s (%s): expected %s, got %s" % (name, where, code or "no error", got or "no error"))
        if ebnf is not None:
            if tokens is None:
                failures.append("%s (%s): the lexer rejects it" % (name, where))
            else:
                acc = GRAMMAR.accepts(tokens, KEYWORDS)
                if acc != ebnf:
                    failures.append("%s (%s): the EBNF %s it" % (name, where, "accepts" if acc else "rejects"))
    expect(not failures, "\n    ".join(failures))


# ---------------------------------------------------------------------------
# 6. Diagnostic codes (section 15, docs/ux/US-004.md).
# ---------------------------------------------------------------------------

def code_tables():
    out = {}
    for sub in ("15.1", "15.2", "15.3"):
        rows = re.findall(r"^\| `([EW]\d{4})` \| ([^|]*(?:\\\|[^|]*)*) \|", section(sub), flags=re.M)
        out[sub] = rows
    return out


@check
def codes_are_unique_and_in_their_ranges():
    tables = code_tables()
    allc = [c for rows in tables.values() for c, _ in rows]
    dup = sorted({c for c in allc if allc.count(c) > 1})
    expect(not dup, "codes defined twice: %s" % dup)
    us004 = read(US004_PATH)
    ranges = dict(re.findall(r"^\| `E(\d)001`–`E\d999` \| ([^|]+) \|", us004, flags=re.M))
    expect(set(ranges) >= {"1", "2", "3"}, "US-004 brief has no E1/E2/E3 ranges")
    want = {"15.1": ("E1",), "15.2": ("E2", "W2"), "15.3": ("E3",)}
    for sub, rows in tables.items():
        for c, _ in rows:
            expect(c[:2] in want[sub] and 1 <= int(c[1:]) - int(c[1]) * 1000 <= 999,
                   "%s in section %s is outside its range" % (c, sub))
    expect("parser" in ranges["1"], "US-004: E1xxx is %r" % ranges["1"])
    expect("Walidacja" in ranges["2"], "US-004: E2xxx is %r" % ranges["2"])
    expect("zasad" in ranges["3"], "US-004: E3xxx is %r" % ranges["3"])
    for sub, rows in tables.items():
        for c, meaning in rows:
            meaning = meaning.strip()
            expect(not meaning[:1].isupper() and not meaning.endswith("."),
                   "%s: message %r must start lowercase and have no final period" % (c, meaning))


@check
def every_code_in_the_text_is_defined():
    defined = {c for rows in code_tables().values() for c, _ in rows}
    body = SPEC.split("\n## 15. Diagnostic codes", 1)[0] + SPEC.split("\n## 16. ", 1)[1]
    used = set(re.findall(r"\b([EW]\d{4})\b", body))
    missing = sorted(used - defined)
    expect(not missing, "codes used in the text but not defined in section 15: %s" % missing)


@check
def dsl_codes_in_the_ux_briefs_are_defined_with_the_same_meaning():
    tables = {c: m for rows in code_tables().values() for c, m in rows}
    for path in (US004_PATH, os.path.join(ROOT, "docs", "ux", "US-101.md")):
        text = read(path)
        for code, msg in re.findall(r"(?:error|warning)\[([EW][123]\d{3})\]: ([^\n`]+)", text):
            expect(code in tables, "%s uses %s, not defined in section 15" % (os.path.basename(path), code))
    expect("unknown zone" in tables["E2003"], "E2003 is %r" % tables["E2003"])
    expect("unresolved assumption" in tables["W2101"], "W2101 is %r" % tables["W2101"])
    expect("unsupported DSL version" in tables["E1001"], "E1001 is %r" % tables["E1001"])
    expect("`=` in a condition" in tables["E1012"], "E1012 is %r" % tables["E1012"])
    expect("`..`" in tables["E1020"], "E1020 is %r" % tables["E1020"])


@check
def codes_raised_by_these_tools_are_defined():
    defined = {c for rows in code_tables().values() for c, _ in rows}
    src = "".join(read(os.path.join(HERE, f)) for f in os.listdir(HERE) if f.endswith(".py") and f != "check_spec.py")
    used = set(re.findall(r'"([EW][123]\d{3})"', src))
    expect(used <= defined, "codes used by tests/spec but not in section 15: %s" % sorted(used - defined))


# ---------------------------------------------------------------------------
# 7. Cross references.
# ---------------------------------------------------------------------------

@check
def section_references_exist():
    numbers = set(re.findall(r"^#{2,4} (\d+(?:\.\d+)*)\.? ", SPEC, flags=re.M))
    refs = []
    for m in re.finditer(r"\bsections? (\d+(?:\.\d+)*(?:(?:, | and | or )\d+(?:\.\d+)*)*)", SPEC):
        refs.extend(re.split(r", | and | or ", m.group(1)))
    for sec in ("17.1", "17.3", "18.1"):
        for m in re.finditer(r"^\| [^|]* \| ((?:\d+(?:\.\d+)?(?:, )?)+) \|$", section(sec), flags=re.M):
            refs.extend(m.group(1).split(", "))
    bad = sorted({r.rstrip(".") for r in refs} - numbers)
    expect(not bad, "references to sections that do not exist: %s" % bad)


@check
def table_of_contents_matches_headings():
    toc = re.findall(r"^\d+\. \[(.*?)\]\(#(.*?)\)$", SPEC, flags=re.M)
    heads = re.findall(r"^## (\d+\. .*)$", SPEC, flags=re.M)
    expect([t for t, _ in toc] == [re.sub(r"^\d+\. ", "", h) for h in heads], "contents and headings differ")
    for (title, anchor), head in zip(toc, heads):
        slug = re.sub(r"[^a-z0-9 _-]", "", head.lower()).replace(" ", "-")
        expect(slug == anchor, "anchor #%s does not match heading %r (#%s)" % (anchor, head, slug))


# ---------------------------------------------------------------------------
# 8. Randomness (section 11).
# ---------------------------------------------------------------------------

def vector_rows():
    rows = re.findall(r"^\| (.*?) \| (.*?) \|$", section("11.5"), flags=re.M)
    return {k: v for k, v in rows if k not in ("Input", "---")}


def ints(text):
    return [int(x, 0) for x in re.findall(r"0x[0-9a-f]+|\d+", text)]


@check
def rng_vectors_of_11_5():
    rows = vector_rows()
    sm = SplitMix64(1234567)
    expect(ints(rows["SplitMix64 from 1234567, first 5 outputs"]) == [sm.next() for _ in range(5)], "SplitMix64 from 1234567")
    expect(ints(rows["rules stream of seed 0: state words"]) == rules_stream(0).s, "state words of seed 0")
    r = rules_stream(0)
    expect(ints(rows["rules stream of seed 0, first 5 outputs"]) == [r.next() for _ in range(5)], "rules stream of seed 0")
    r = rules_stream(42)
    expect(ints(rows["rules stream of seed 42, first 5 outputs"]) == [r.next() for _ in range(5)], "rules stream of seed 42")
    expect(ints(rows["`mix64(1)`"]) == [mix64(1), mix64(1)], "mix64(1)")
    r = Xoshiro256StarStar.stream(42, 1)
    expect(ints(rows["stream 1 of seed 42, first 3 outputs"]) == [r.next() for _ in range(3)], "stream 1 of seed 42")
    shuffled = rules_stream(42).shuffle(list(range(10)))
    expect(ints(rows["shuffle of `[0, 1, ..., 9]`, rules stream of seed 42"]) == shuffled, "shuffle: got %s" % shuffled)
    r = rules_stream(7)
    rolls = [r.roll(1, 6) for _ in range(10)]
    expect(ints(rows["ten times `roll 1 to 6`, rules stream of seed 7"]) == rolls, "rolls: got %s" % rolls)


@check
def rng_matches_public_reference_vectors():
    # Vigna's splitmix64.c and xoshiro256starstar.c, as used by the test
    # suites of the rand_xoshiro crate (values recomputed here, not copied
    # from the spec).
    sm = SplitMix64(1477776061723855037)
    expect([sm.next() for _ in range(5)] == [
        1985237415132408290, 2979275885539914483, 13511426838097143398,
        8488337342461049707, 15141737807933549159], "SplitMix64 reference vector")
    sm = SplitMix64(0)
    expect(sm.next() == 0xE220A8397B1DCDAF, "SplitMix64(0) first output")
    x = Xoshiro256StarStar([1, 2, 3, 4])
    expect([x.next() for _ in range(10)] == [
        11520, 0, 1509978240, 1215971899390074240, 1216172134540287360,
        607988272756665600, 16172922978634559625, 8476171486693032832,
        10595114339597558777, 2904607092377533576], "xoshiro256** reference vector, state [1, 2, 3, 4]")
    expect(mix64(0) == 0, "mix64(0) must be 0 (11.2)")


@check
def uniform_and_roll_edges():
    for k in (1, 2, 3, 6, 7, 2**32 + 1, 2**63, 2**64 - 1):
        expect(((1 << 64) - k) % k == (1 << 64) % k, "threshold formula for k=%d" % k)
    r = rules_stream(5)
    before = list(r.s)
    expect(r.uniform(1) == 0 and r.s != before, "uniform(1) must draw one number (11.3)")
    expect(rules_stream(5).roll(I64_MIN, I64_MAX) is None, "full 64-bit roll must be E3009 (11.3)")
    expect(rules_stream(5).roll(3, 2) is None, "roll with A > B must be E3009 (9.4)")
    v = rules_stream(5).roll(I64_MIN, I64_MAX - 1)
    expect(I64_MIN <= v <= I64_MAX - 1, "largest allowed roll range")
    r = rules_stream(9)
    s = r.s
    expect(rules_stream(9).shuffle([4]) == [4] and r.s == s, "shuffle of one component draws nothing (9.3)")
    r = rules_stream(11)
    counts = [0] * 6
    for _ in range(60000):
        counts[r.roll(1, 6) - 1] += 1
    expect(all(9000 < c < 11000 for c in counts), "roll 1 to 6 is visibly biased: %s" % counts)


# ---------------------------------------------------------------------------
# 9. Arithmetic (section 8.2).
# ---------------------------------------------------------------------------

@check
def integer_division_and_mod_follow_8_2():
    table = [(7, 2, 3, 1), (-7, 2, -4, 1), (7, -2, -4, -1), (7, 3, 2, 1), (-7, 3, -3, 2), (7, -3, -3, -2)]
    for a, b, q, r in table:
        expect(floor_div(a, b) == q, "%d / %d" % (a, b))
        expect(floor_mod(a, b) == r, "%d mod %d" % (a, b))
    sec = section("8.2")
    for a, b, q in re.findall(r"`(-?\d+) / (-?\d+) == (-?\d+)`", sec):
        expect(floor_div(int(a), int(b)) == int(q), "8.2 example %s / %s" % (a, b))
    for a, b, q in re.findall(r"`(-?\d+) mod (-?\d+) == (-?\d+)`", sec):
        expect(floor_mod(int(a), int(b)) == int(q), "8.2 example %s mod %s" % (a, b))
    expect(floor_mod(I64_MIN, -1) == 0, "x mod -1 == 0 never overflows")
    try:
        floor_div(I64_MIN, -1)
        raise Fail("MIN / -1 must be E3003")
    except RuleError as e:
        expect(e.code == "E3003", "MIN / -1 gives %s" % e.code)
    rng = rules_stream(123)
    edge = [I64_MIN, I64_MIN + 1, -2, -1, 1, 2, I64_MAX - 1, I64_MAX]
    for i in range(20000):
        a = edge[i % len(edge)] if i % 3 == 0 else (rng.next() & MASK) - 2**63
        b = edge[(i // 3) % len(edge)] if i % 5 == 0 else ((rng.next() >> rng.uniform(63)) - 2**62)
        if b == 0 or (a == I64_MIN and b == -1):
            continue
        expect(floor_div(a, b) == a // b, "floor_div(%d, %d)" % (a, b))
        expect(floor_mod(a, b) == a % b, "floor_mod(%d, %d)" % (a, b))
        expect(a == b * floor_div(a, b) + floor_mod(a, b), "a == b*(a/b) + a mod b for %d, %d" % (a, b))


# ---------------------------------------------------------------------------
# 10. Executing the examples.
# ---------------------------------------------------------------------------

_engines = {}


def engine(name):
    if name not in _engines:
        _engines[name] = Engine(parse({"nim": NIM, "war": WAR}[name]))
    return _engines[name]


def play(eng, state, choose=lambda legal: legal[0], check_invariants=True):
    while state.outcome is None:
        legal = eng.legal_actions(state, state.current)
        if not legal:
            raise Fail("deadlock at turn %d" % state.turns)
        state = eng.apply(state, choose(legal))
        if check_invariants:
            bad = eng.check_invariants(state)
            if bad:
                raise Fail("invariants %s violated at turn %d" % (bad, state.turns))
    return state


@check
def war_vectors_hand_coded_interpreter():
    rows = vector_rows()
    after = rows["War (`games/war/war.rsm`, default params), seed 42, after setup"]
    t, cond, key, ranks, piles = war_hand.play(42)
    expect(len(piles[1]) == 26 and len(piles[2]) == 26 and "26 cards in each pile" in after, "26 cards each")
    m = re.findall(r"rank (\d+),? (?:and suit )?`(\w+)` \(id (\d+)\)", after)
    expect(len(m) == 2, "cannot read the seed-42 setup row: %r" % after)
    for seat, (rank, suit, cid) in zip((1, 2), m):
        expect(piles[seat][0] == int(cid) and war_hand.face(int(cid)) == (int(rank), suit),
               "seed 42: top of pile(%d) is %s %s, spec says id %s" % (seat, piles[seat][0], war_hand.face(piles[seat][0]), cid))
    m = re.match(r"game ends after (\d+) turns by `(\w+)` with key (\d+): ranks `\[(\d+), (\d+)\]`",
                 rows["War, seed 1, playing the only legal action until the end"])
    got = war_hand.play(1)[:4]
    expect(got == (int(m.group(1)), m.group(2), int(m.group(3)), [int(m.group(4)), int(m.group(5))]),
           "seed 1: got %s" % (got,))
    m = re.match(r"game ends after (\d+) turns by `(\w+)`: ranks `\[(\d+), (\d+)\]`",
                 rows["War, seed 0 and seed 42, same"])
    for seed in (0, 42):
        got = war_hand.play(seed)[:4]
        expect(got == (int(m.group(1)), m.group(2), None, [int(m.group(3)), int(m.group(4))]),
               "seed %d: got %s" % (seed, got))


@check
def war_vectors_generic_interpreter_of_the_parsed_file():
    eng = engine("war")
    for seed in (0, 1, 42):
        s = eng.new_game(2, seed)
        expect(eng.check_invariants(s) == [], "invariant after setup, seed %d" % seed)
        hand = war_hand.play(seed)
        expect(s.zones[("pile", 1)] == hand[4][1] and s.zones[("pile", 2)] == hand[4][2], "setup differs from the hand interpreter, seed %d" % seed)
        end = play(eng, s, check_invariants=(seed == 1))
        expect((end.turns, end.outcome["condition"], end.outcome["key"], end.outcome["ranks"]) == hand[:4],
               "seed %d: generic %s vs hand %s" % (seed, (end.turns, end.outcome), hand[:4]))


@check
def war_note_of_section_17():
    # "seat 1's pile ends with the 51st card of the shuffled box (position 50) on top"
    for seed in (0, 1, 42, 99):
        box = rules_stream(seed).shuffle(list(range(52)))
        piles = war_hand.setup(seed)[1]
        expect(piles[1][0] == box[50] and piles[2][0] == box[51], "seed %d" % seed)


@check
def component_ids_follow_7_4():
    eng = engine("war")
    eng.new_game(2, 0)
    faces = [(k, f["rank"], f["suit"]) for k, f in eng.faces]
    expect(faces[0] == ("playing_card", 2, "clubs") and faces[1] == ("playing_card", 2, "diamonds")
           and faces[2] == ("playing_card", 2, "hearts") and faces[3] == ("playing_card", 2, "spades")
           and faces[4] == ("playing_card", 3, "clubs") and faces[51] == ("playing_card", 14, "spades")
           and len(faces) == 52, "ids of 7.4")
    eng = engine("nim")
    s = eng.new_game(2, 0)
    expect(s.zones[("heap", "left")] == [0, 1, 2] and s.zones[("heap", "middle")] == [3, 4, 5, 6]
           and s.zones[("heap", "right")] == list(range(7, 12)), "Nim note of section 17")


@check
def nim_first_turn_offers_the_nine_actions_of_10_3():
    eng = engine("nim")
    s = eng.new_game(2, 0)
    got = [action_text(a) for a in eng.legal_actions(s, 1)]
    want = ["take(which: %s, amount: %d)" % (h, n) for h in ("left", "middle", "right") for n in (1, 2, 3)]
    expect(got == want, "got %s" % got)
    m = re.search(r"offers, in this order, (.*?): nine actions", section("10.3"))
    listed = re.findall(r"`(take\(.*?\))`", m.group(1))
    expect(listed == [want[0], want[1], want[2], want[3], want[-1]], "10.3 example lists %s" % listed)
    expect(eng.legal_actions(s, 2) == [], "seat 2 is not the current player")


@check
def nim_goal_first_player_wins_holds():
    # 7.14 / nim.rsm: "3-4-5 with at most 3 per turn is a first-player win".
    eng = engine("nim")
    memo = {}

    def key(s):
        return (tuple(len(s.zones[("heap", h)]) for h in ("left", "middle", "right")), s.current)

    def wins(s):  # does the player to move win?
        k = key(s)
        if k not in memo:
            res = False
            for a in eng.legal_actions(s, s.current):
                n = eng.apply(s, a)
                if n.outcome is not None:
                    if n.outcome["ranks"][a["player"] - 1] == 1:
                        res = True
                        break
                elif not wins(n):
                    res = True
                    break
            memo[k] = res
        return memo[k]

    expect(wins(eng.new_game(2, 0)), "seat 1 does not win 3-4-5 with max_take 3")
    memo.clear()
    # Grundy values n mod 4: 1 xor 2 xor 3 == 0, a second-player win.
    expect(not wins(eng.new_game(2, 0, {"left_size": 1, "middle_size": 2, "right_size": 3})),
           "1-2-3 with max_take 3 must be a second-player win")


@check
def random_playouts_have_no_rule_errors():
    rng = Xoshiro256StarStar.stream(2026, 1)  # not stream 0 (11.2)
    nim = engine("nim")
    lengths = set()
    for i in range(300):
        s = play(nim, nim.new_game(2, i), lambda legal: legal[rng.uniform(len(legal))])
        lengths.add(s.turns)
        expect(s.outcome["condition"] == "last_stone_taken", "Nim outcome %s" % s.outcome)
        expect(sorted(s.outcome["ranks"]) == [1, 2], "Nim ranks %s" % s.outcome["ranks"])
    expect(min(lengths) >= 4 and max(lengths) <= 12, "Nim lengths %s outside 4..12" % sorted(lengths))
    for over in ({"left_size": 20, "middle_size": 20, "right_size": 20, "max_take": 20}, {"max_take": 1}):
        play(nim, nim.new_game(2, 0, over), lambda legal: legal[rng.uniform(len(legal))])
    war = engine("war")
    for seed in range(5):
        a = play(war, war.new_game(2, seed), check_invariants=False)
        b = play(war, war.new_game(2, seed), check_invariants=False)
        expect((a.turns, a.outcome) == (b.turns, b.outcome), "War seed %d is not deterministic" % seed)
        expect((a.turns, a.outcome["condition"], a.outcome["key"], a.outcome["ranks"]) == war_hand.play(seed)[:4], "War seed %d differs" % seed)
    s = war.new_game(2, 1, {"max_turns": 1})
    s = war.apply(s, war.legal_actions(s, 1)[0])
    expect(s.outcome == {"condition": "turn_limit", "key": None, "ranks": [1, 1]}, "max_turns 1: %s" % s.outcome)
    for bad, code in (({"max_turns": 0}, "E2036"), ({"nope": 1}, "E2035"), ({"max_turns": True}, "E2036")):
        try:
            war.new_game(2, 1, bad)
            raise Fail("override %s accepted" % bad)
        except RuleError as e:
            expect(e.code == code, "override %s gives %s, expected %s" % (bad, e.code, code))
    try:
        war.new_game(3, 1)
        raise Fail("3 players accepted")
    except RuleError as e:
        expect(e.code == "E2037", "3 players gives %s" % e.code)


# ---------------------------------------------------------------------------
# 10a. US-207: graph functions, the needs of Ticket to Ride, version 0.
# ---------------------------------------------------------------------------

def graph_of_7_5():
    """Edges of the board fragment with edge fields in section 7.5."""
    body = [b for h, l, b, _ in code_blocks() if h.startswith("#### Graphs") and "edge track(" in b][0]
    board = parse(("dsl 0\n\n" + body).encode())["board"][0]
    track = [t for t in board["edges"] if t["name"] == "track"][0]
    nodes = board["nodes"][0]["values"]
    return nodes, [(e["name"], e["a"], e["b"], e["values"][0]["value"]) for e in track["edges"]]


def connected_by(edges, x, y):
    # Written from section 8.7: a path in the subgraph, or x == y.
    reach, todo = {x}, [x]
    while todo:
        v = todo.pop()
        for _, a, b, _ in edges:
            for u, w in ((a, b), (b, a)):
                if u == v and w not in reach:
                    reach.add(w)
                    todo.append(w)
    return y in reach


def longest_trail_of(edges):
    # Section 8.7: the largest weight of a sequence of pairwise different
    # edges, each joining the end of the previous one. Brute force over
    # every order of every subset, so that it does not share an algorithm
    # with the depth-first search that implementations will use.
    from itertools import permutations
    best = 0
    for k in range(1, len(edges) + 1):
        for seq in permutations(edges, k):
            for start in (seq[0][1], seq[0][2]):
                v, ok = start, True
                for _, a, b, _ in seq:
                    if v == a:
                        v = b
                    elif v == b:
                        v = a
                    else:
                        ok = False
                        break
                if ok:
                    best = max(best, sum(e[3] for e in seq))
    return best


@check
def graph_function_examples_of_8_7():
    # US-207 D-1 D-3: the table of section 8.7 on the board of section 7.5.
    nodes, edges = graph_of_7_5()
    by_name = {e[0]: e for e in edges}
    rows = re.findall(r"^\| (none|`[a-z_0-9`, ]+`|all four) \| `(true|false)` \| (\d+) \|$", section("8.7"), flags=re.M)
    expect(len(rows) == 5, "8.7 example table has %d rows" % len(rows))
    for claimed, conn, longest in rows:
        if claimed == "none":
            sub = []
        elif claimed == "all four":
            sub = list(edges)
        else:
            sub = [by_name[n] for n in re.findall(r"`([a-z_0-9]+)`", claimed)]
        got = (connected_by(sub, "ashford", "corrin"), longest_trail_of(sub))
        expect(got == (conn == "true", int(longest)), "8.7 row %s: spec %s %s, computed %s" % (claimed, conn, longest, got))
    expect(connected_by([], "dunmore", "dunmore"), "connected(x, x, ...) is true (8.7)")
    expect(len(nodes) == 4 and len(edges) == 4, "7.5 board: %s %s" % (nodes, edges))


def contract_needs():
    """Numbers and blocking needs of part 4 of the shared rules description."""
    text = read(TTR_PATH)
    part = text.split("\n## 4. ", 1)[1].split("\n## 5. ", 1)[0]
    numbers = [int(n) for n in re.findall(r"^\| (\d+) \| \*\*", part, flags=re.M)]
    m = re.search(r"Pkt ([\d, ]+) i (\d+) są blokujące", part)
    blocking = [int(x) for x in m.group(1).split(", ")] + [int(m.group(2))]
    m = re.search(r"część \(([\d, ]+)\) jest tak uciążliwa", part)
    awkward = [int(x) for x in m.group(1).split(", ")]
    return numbers, blocking, awkward


@check
def section_18_1_answers_every_need_of_ticket_to_ride():
    # US-207 D-11: every point of part 4 of docs/games/ticket-to-ride.md has
    # a construct or an explicit decision in section 18.1; the blocking and
    # awkward ones get a construct, not a decision to keep a workaround.
    if not os.path.exists(TTR_PATH):
        return  # the private corpus is not part of every checkout (US-206)
    numbers, blocking, awkward = contract_needs()
    expect(numbers == list(range(1, 23)), "part 4 lists %s" % numbers)
    rows = {int(n): (what, how, refs) for n, what, how, refs in
            re.findall(r"^\| (\d+) \| ([^|]+) \| ([^|]+) \| ([^|]+) \|$", section("18.1"), flags=re.M)}
    expect(sorted(rows) == numbers, "18.1 answers %s, part 4 has %s" % (sorted(rows), numbers))
    for n in blocking + awkward:
        expect(not rows[n][1].strip().startswith("Decision"), "need %d is blocking or awkward but 18.1 only decides" % n)
    for n, (_, how, refs) in rows.items():
        expect(how.strip(), "need %d has no answer" % n)
        expect(refs.strip(), "need %d has no section" % n)


@check
def version_0_still_reads_nim_and_war_the_same():
    # US-207 D-9 N-1 (section 19): no corpus file uses a new reserved word,
    # and the AST of Nim and War gains only the empty fields of section 13.4.
    new_reserved = {"table", "faces", "procedure", "procedures", "do", "at", "parallel", "connected", "longest_trail"}
    expect(new_reserved <= KEYWORDS | PREDECLARED, "section 19 names words that are not reserved")
    for name, data in (("nim", NIM), ("war", WAR)):
        words = {t.text for t in lex(data)[0] if t.kind in ("IDENT", "KW")}
        names = {n for n, _ in global_names(parse(data))}
        expect(not (names & new_reserved), "%s declares %s" % (name, names & new_reserved))
        expect(not (words & {"table", "faces", "procedure", "procedures", "do"}), "%s uses a new keyword" % name)
        ast = parse(data)
        expect(ast["procedures"] == [], "%s: procedures" % name)
        for st in ast["turn"]["steps"]:
            expect(st["when"] is None and st["repeat"] is False and st["otherwise"] is None, "%s: step %s" % (name, st))

        def f(e):
            if e["node"] == "move":
                expect(e["pattern"] is None, "%s: move with a pattern" % name)
            if e["node"] == "comprehension":
                expect(e["args"] == [] and e["filter"] is None, "%s: comprehension" % name)
        from rsm_validate import walk_expr
        walk_expr(ast, f)


@check
def comprehension_with_arguments_has_the_shape_of_13_4():
    # US-207 D-5: the AST example of section 13.4.
    text = spec_cases.base(when="connected(t.a, t.b, r for r in track if c)")
    when = parse(text.encode())["end"][0]["when"]
    when = strip_trivia(when)
    want = {"node": "comprehension", "callee": "connected",
            "args": [{"node": "attr", "object": {"node": "name", "name": "t"}, "attr": "a"},
                     {"node": "attr", "object": {"node": "name", "name": "t"}, "attr": "b"}],
            "body": {"node": "name", "name": "r"}, "var": "r", "over": {"node": "name", "name": "track"},
            "filter": {"node": "name", "name": "c"}}
    expect(when == want, "13.4 comprehension: %s" % json.dumps(when))
    expect(list(when) == ["node", "callee", "args", "body", "var", "over", "filter"], "13.3 field order %s" % list(when))
    sec = section("13.4")
    for node in ("table", "procedure", "face", "row", "edge", "move_one", "do"):
        expect(("| `%s` |" % node) in sec, "13.4 does not define `%s`" % node)


@check
def engine_refuses_what_it_does_not_implement():
    # US-207: the mini engine runs Nim and War only; it must not silently run
    # the new constructs with v0 semantics.
    try:
        Engine(parse(SKETCH))
        raise Fail("the mini engine accepted the sketch of section 17.2")
    except NotImplementedError:
        pass


# ---------------------------------------------------------------------------
# 11. JSON shapes (sections 12, 13).
# ---------------------------------------------------------------------------

def json_blocks():
    return {h.split(" ", 2)[1]: json.loads(b) for h, lang, b, _ in code_blocks() if lang == "json"}


@check
def json_blocks_are_valid_and_match_the_examples():
    blocks = json_blocks()
    expect(set(blocks) == {"12.1", "12.2", "12.3", "13.2", "13.3"}, "json blocks in %s" % sorted(blocks))
    nim = engine("nim")
    s = nim.new_game(2, 0)
    legal = nim.legal_actions(s, 1)
    expect(blocks["12.1"] in [dict(a, args=dict(a["args"])) for a in legal], "12.1 action is not a legal Nim action")
    expect(list(blocks["12.1"]) == ["player", "action", "args"], "12.1 key order")
    obs = nim.observation(s, 1)
    ex = blocks["12.2"]
    expect(list(ex) == list(obs), "12.2 keys %s vs %s" % (list(ex), list(obs)))
    for k in ex:
        if k == "zones":
            expect(obs["zones"][: len(ex["zones"])] == ex["zones"], "12.2 zones")
            expect([(z["zone"], z["key"]) for z in obs["zones"][len(ex["zones"]):]]
                   == [("heap", "middle"), ("heap", "right"), ("taken", None)], "12.2 abridged zones")
        else:
            expect(obs[k] == ex[k], "12.2 %s: %r vs %r" % (k, obs[k], ex[k]))
    war = engine("war")
    wobs = war.observation(war.new_game(2, 42), 1)
    note = json.loads(re.search(r"In War, `pile\(2\)` seen by seat 1 is `(\{.*?\})`", section("12.2")).group(1))
    expect(note in wobs["zones"], "12.2 War note: %s not in %s" % (note, wobs["zones"]))
    end = play(war, war.new_game(2, 1), check_invariants=False)
    expect(end.outcome == blocks["12.3"], "12.3 outcome %s vs War seed 1 %s" % (blocks["12.3"], end.outcome))
    root = parse(NIM)
    expect(list(blocks["13.2"]) == list(root), "13.2 root keys %s vs %s" % (list(blocks["13.2"]), list(root)))
    expect(blocks["13.2"]["players"] == root["players"] and blocks["13.2"]["dsl"] == root["dsl"]
           and blocks["13.2"]["scoring"] == root["scoring"], "13.2 values")
    take = strip_trivia(root["actions"][0])
    expect(take == blocks["13.3"], "13.3 AST of `take`:\n      spec %s\n      mine %s" % (json.dumps(blocks["13.3"]), json.dumps(take)))


# ---------------------------------------------------------------------------

def main(argv):
    if hasattr(sys.stdout, "reconfigure"):
        # Messages quote the spec, which is UTF-8; Windows consoles are not.
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    verbose = "-v" in argv
    only = argv[argv.index("-k") + 1] if "-k" in argv else None
    failed = 0
    start = time.time()
    for fn in CHECKS:
        if only and only not in fn.__name__:
            continue
        t0 = time.time()
        try:
            fn()
            if verbose:
                print("ok    %-60s %.2fs" % (fn.__name__, time.time() - t0))
        except Fail as e:
            failed += 1
            print("FAIL  %s\n    %s" % (fn.__name__, e))
        except Exception as e:  # a crash of a check is a failure too
            failed += 1
            print("ERROR %s\n    %s: %s" % (fn.__name__, type(e).__name__, e))
    total = sum(1 for fn in CHECKS if not only or only in fn.__name__)
    print("%d checks, %d failed, %.1fs" % (total, failed, time.time() - start))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
