# US-207 D-1 D-3 D-11 E-1 N-1: runs the constructs of US-207 instead of only
# parsing them. Written by the tester of US-207 from docs/dsl-spec.md and
# docs/games/ticket-to-ride.md (part 3 and 5), without the engine and without
# tests/spec/ttr_contract/:
#
# - rsm_exec.py, a second interpreter of the AST, runs Nim and War (the
#   vectors of section 11.5 must not change) and the sketch of section 17.2;
# - `connected` and `longest_trail`, called through the DSL, against brute
#   force on random small multigraphs;
# - the sketch with the contract's data (ttr_sketch.py) against the vectors
#   of part 5 of the contract and, decision by decision, against ttr_hand.py,
#   a hand-coded reading of part 3 of the contract.
#
# Run from anywhere:   python3 -I tests/spec/check_us207.py [-v] [-k NAME] [--full]
# Without --full the long runs use fewer seeds (the Rust test runs this way).
# Exit code 0 when every check passes, 1 otherwise. Standard library only.
# Private test data (US-206): the Ticket to Ride checks use docs/games/ and
# are skipped when that file is absent.

import itertools
import os
import re
import sys
import time
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout

from rsm_parser import parse, strip_trivia  # noqa: E402
from rsm_rng import Xoshiro256StarStar  # noqa: E402
from rsm_exec import Engine, Player, RuleError  # noqa: E402
from rsm_validate import validate  # noqa: E402
import ttr_hand  # noqa: E402
import ttr_sketch  # noqa: E402
import war_hand  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
SPEC = open(os.path.join(ROOT, "docs", "dsl-spec.md"), encoding="utf-8").read()
TTR_MD = os.path.join(ROOT, "docs", "games", "ticket-to-ride.md")
FULL = "--full" in sys.argv


def read_game(rel):
    with open(os.path.join(ROOT, rel), "rb") as f:
        return f.read()


def sketch_text():
    sec = SPEC.split("\n### 17.2 ", 1)[1].split("\n### 17.3 ", 1)[0]
    blocks = re.findall(r"```text\n(.*?)```", sec, flags=re.S)
    assert len(blocks) == 1, "section 17.2 has %d text blocks" % len(blocks)
    return blocks[0]


SKETCH = sketch_text()
CHECKS = []


class Fail(Exception):
    pass


def check(f):
    CHECKS.append(f)
    return f


def expect(cond, msg):
    if not cond:
        raise Fail(msg)


def ast_of(text):
    raw = parse(text.encode() if isinstance(text, str) else text)
    return raw, strip_trivia(raw)


def play(eng, s, pick, limit=100_000, on_decision=None):
    """Drive a game; return (state, number of actions)."""
    acts = 0
    while s.outcome is None:
        la = eng.legal_actions(s, s.current)
        if not la:
            raise Fail("deadlock: no legal action in step `%s` at turn %d" % (eng.steps[s.step]["name"], s.turns))
        if on_decision:
            on_decision(s, la)
        s = eng.apply(s, la[pick(len(la))], check=False)
        acts += 1
        if acts > limit:
            raise Fail("game does not end after %d actions" % limit)
    return s, acts


def pickers(seed):
    bot = Xoshiro256StarStar.stream(seed, 1)
    return {"random": lambda n: bot.uniform(n), "first": lambda n: 0, "last": lambda n: n - 1}


# ---------------------------------------------------------------------------
# 1. The interpreter on v0: Nim and War give what they gave before US-207.
# ---------------------------------------------------------------------------

@check
def exec_runs_nim_and_war_as_before():
    # US-207 N-1 (section 19): Nim and War are unchanged; section 10.3
    # example and the War rows of section 11.5.
    _, nim = ast_of(read_game("games/nim/nim.rsm"))
    e = Engine(nim, 2)
    s = e.new_game(0)
    la = e.legal_actions(s, Player(1))
    expect(len(la) == 9 and la[0] == (1, "take", ("left", 1)) and la[-1] == (1, "take", ("right", 3)),
           "Nim first turn: %s" % la)
    _, war = ast_of(read_game("games/war/war.rsm"))
    e = Engine(war, 2)
    s = e.new_game(42)
    p1, p2 = s.zones[("pile", Player(1))], s.zones[("pile", Player(2))]
    expect(len(p1) == 26 and len(p2) == 26 and p1[0] == 48 and p2[0] == 2, "War seed 42 after setup")
    for seed, turns, cond, key, ranks in ((1, 234, "out_of_cards", 1, [2, 1]), (0, 2000, "turn_limit", None, [1, 1]),
                                          (42, 2000, "turn_limit", None, [1, 1])):
        end, _ = play(e, e.new_game(seed), lambda n: 0)
        o = end.outcome
        expect((end.turns, o["condition"], o["key"], o["ranks"]) == (turns, cond, key, ranks),
               "War seed %d: %s after %d turns" % (seed, o, end.turns))
        hand = war_hand.play(seed)
        expect(hand[:4] == (turns, cond, key, ranks), "war_hand seed %d: %s" % (seed, hand[:4]))


# ---------------------------------------------------------------------------
# 2. The sketch of section 17.2 runs.
# ---------------------------------------------------------------------------

def sketch_invariants(eng, s):
    total = sum(len(v) for v in s.zones.values())
    expect(total == len(eng.comp_kind), "components: %d of %d" % (total, len(eng.comp_kind)))
    for name, key in eng.counter_instances:
        lo, hi, _ = eng.counter_range[name]
        expect(lo <= s.counters[(name, key)] <= hi, "counter %s(%s) out of range" % (name, key))
    for (z, _), seq in s.zones.items():
        if not eng.zone_decl[z]["ordered"]:
            expect(seq == sorted(seq), "unordered zone %s not sorted by id" % z)


@check
def sketch_of_17_2_runs_without_rule_errors_and_ends():
    # US-207 D-3 F-1: guards, `repeat`, `otherwise`, procedures, patterns,
    # positions, `turn_end` and the final scoring, on several seeds and
    # drivers; components are conserved and every non-terminal state has an
    # action.
    raw, ast = ast_of(SKETCH)
    expect(not validate(raw), "sketch: %s" % validate(raw))
    eng = Engine(ast, 2)
    expect(len(eng.comp_kind) == 40, "sketch has %d components" % len(eng.comp_kind))
    # Section 17.2 notes: train cards 0 - 23 colors, 24 - 33 locomotives,
    # tickets 34 - 39 in row order.
    expect([eng.face(i)[1]["face"] for i in (0, 7, 8, 16, 23, 24, 33)] ==
           ["red", "red", "blue", "green", "green", "locomotive", "locomotive"], "train card ids")
    expect(eng.face(34) == ("ticket", {"a": "ashford", "b": "bramble", "points": 3}) and
           eng.face(39) == ("ticket", {"a": "corrin", "b": "dunmore", "points": 5}), "ticket ids")
    endings = {}
    seeds = range(40 if FULL else 12)
    for seed in seeds:
        for kind, pick in pickers(seed).items():
            s = eng.new_game(seed)
            sketch_invariants(eng, s)
            end, acts = play(eng, s, pick, limit=5000, on_decision=lambda st, la: sketch_invariants(eng, st))
            sketch_invariants(eng, end)
            expect(all(not end.zones[("pending", Player(p))] for p in (1, 2)), "pending tickets at the end")
            endings[end.outcome["condition"]] = endings.get(end.outcome["condition"], 0) + 1
    expect(set(endings) <= {"final_round", "stalemate", "turn_limit"}, "endings %s" % endings)


@check
def sketch_runs_with_params_at_their_bounds():
    # US-207 D-8 F-1: the guards use `cards_per_draw` and `market_size`;
    # at the bounds of the params the sketch still has an action in every
    # non-terminal state and no rule error. With 3 trains the last round of
    # section 7.10 starts after the first claim.
    _, ast = ast_of(SKETCH)
    endings = set()
    for over in ({"cards_per_draw": 1}, {"cards_per_draw": 3}, {"cards_per_draw": 5}, {"market_size": 1},
                 {"market_size": 9}, {"starting_trains": 3}, {"starting_trains": 99}, {"max_turns": 1}, {"max_turns": 7},
                 {"cards_per_draw": 5, "market_size": 9, "starting_trains": 3}):
        eng = Engine(ast, 2, over)
        for seed in range(6):
            for kind, pick in pickers(seed).items():
                s = eng.new_game(seed)
                end, _ = play(eng, s, pick, limit=5000, on_decision=lambda st, la: sketch_invariants(eng, st))
                endings.add(end.outcome["condition"])
                if over.get("max_turns") == 1:
                    expect(end.turns == 1 and end.outcome["condition"] == "turn_limit", "max_turns 1: %s" % end.outcome)
    expect(endings == {"final_round", "stalemate", "turn_limit"}, "endings seen: %s" % endings)


@check
def sketch_turn_flow_follows_10_10():
    # US-207 D-1 (sections 7.8, 10.10): the opening turns choose tickets only,
    # a first non-locomotive card is followed by `second_draw` in the same
    # turn, `drawn` is 0 at the start of every turn (the `turn_end` trigger),
    # `draw_tickets` is followed by `choose_tickets`.
    _, ast = ast_of(SKETCH)
    eng = Engine(ast, 2)
    names = [st["name"] for st in eng.steps]
    seen = set()
    for seed in range(8):
        s = eng.new_game(seed)
        pick = pickers(seed)["random"]
        while s.outcome is None:
            step = names[s.step]
            if s.turns < 2:
                expect(step == "choose_tickets", "opening turn in step %s" % step)
            la = eng.legal_actions(s, s.current)
            a = la[pick(len(la))]
            before = (s.current, s.turns)
            t = eng.apply(s, a, check=False)
            nxt = names[t.step]
            same_turn = (t.current, t.turns) == before
            if t.outcome is None:
                if a[1] == "draw_tickets":
                    expect(same_turn and nxt == "choose_tickets", "after draw_tickets: %s" % nxt)
                if a[1] in ("claim_route", "pass", "keep_tickets") or step == "second_draw":
                    expect(not same_turn, "%s in %s did not end the turn" % (a[1], step))
                if a[1] == "draw_face_up" and a[2] == ("locomotive",):
                    expect(not same_turn, "a face-up locomotive did not end the turn")
                if not same_turn:
                    expect(t.counters[("drawn", None)] == 0, "drawn not reset by turn_end")
                if same_turn:
                    seen.add((step, nxt))
            s = t
    expect({("main", "second_draw"), ("main", "choose_tickets")} <= seen, "transitions seen: %s" % seen)


# ---------------------------------------------------------------------------
# 3. `connected` and `longest_trail` against brute force (section 8.7).
# ---------------------------------------------------------------------------

def brute_trail(edges):
    best = 0
    for k in range(1, len(edges) + 1):
        for seq in itertools.permutations(edges, k):
            for start in (seq[0][0], seq[0][1]):
                v, ok = start, True
                for a, b, _ in seq:
                    if v == a:
                        v = b
                    elif v == b:
                        v = a
                    else:
                        ok = False
                        break
                if ok:
                    best = max(best, sum(w for _, _, w in seq))
    return best


def brute_connected(edges, x, y):
    # Union of nodes over every subset closure: repeated relaxation.
    comp = {x}
    for _ in range(len(edges) + 1):
        for a, b, _ in edges:
            if a in comp or b in comp:
                comp |= {a, b}
    return y in comp


def graph_game(nodes, edges):
    rows = "\n".join("      e%d: %s, %s, %d" % (i, a, b, w) for i, (a, b, w) in enumerate(edges))
    return ("dsl 0\n\ngame g {\n  title: \"G\"\n}\n\nplayers {\n  count: 2\n}\n\n"
            "components {\n  counter on per road: int 0 to 1 = 0\n}\n\n"
            "board {\n  graph map {\n    node town { %s }\n\n    edge road(length: int 0 to 9) {\n%s\n    }\n  }\n}\n\n"
            "turn {\n  order: seats\n\n  step main { choose: noop }\n}\n\n"
            "actions {\n  action noop {\n    effect {\n      on(e0) = 0\n    }\n  }\n}\n\n"
            "end {\n  condition stop {\n    when: true\n    outcome: draw\n  }\n}\n\n"
            "invariants {\n"
            "  invariant lt: longest_trail(r.length for r in road if on(r) == 1) >= 0\n"
            "  invariant cn: connected(n0, n1, r for r in road if on(r) == 1)\n"
            "}\n") % (", ".join(nodes), rows)


@check
def graph_functions_agree_with_brute_force():
    # US-207 D-1 D-3 (section 8.7): the value is defined, the algorithm is
    # free. Random multigraphs with parallel edges, loops of the trail
    # through repeated nodes and disconnected parts; the filter selects a
    # random subset through a counter, as `claimed_by` does in the sketch.
    rng = Xoshiro256StarStar.stream(2077, 9)
    cases = 1000 if FULL else 300
    for case in range(cases):
        nn = 2 + rng.uniform(4)
        nodes = ["n%d" % i for i in range(nn)]
        edges = []
        for _ in range(1 + rng.uniform(8)):
            a = rng.uniform(nn)
            b = rng.uniform(nn - 1)
            b = b + 1 if b >= a else b
            edges.append((nodes[a], nodes[b], rng.uniform(10)))
        raw, ast = ast_of(graph_game(nodes, edges))
        eng = Engine(ast, 2)
        s = eng.new_game(case)
        chosen = [rng.uniform(3) > 0 for _ in edges]
        for i, c in enumerate(chosen):
            s.counters[("on", "e%d" % i)] = 1 if c else 0
        sub = [e for e, c in zip(edges, chosen) if c]
        lt = eng.evaluate(s, ast["invariants"][0]["expr"]["left"])
        cn = eng.evaluate(s, ast["invariants"][1]["expr"])
        expect(lt == brute_trail(sub), "case %d: longest_trail %d, brute force %d on %s" % (case, lt, brute_trail(sub), sub))
        expect(cn == brute_connected(sub, "n0", "n1"), "case %d: connected %s on %s" % (case, cn, sub))
        expect(ttr_hand.trail(sub) == lt, "case %d: ttr_hand.trail differs" % case)
    # x == y is connected even without edges; a negative weight is E3017.
    raw, ast = ast_of(graph_game(["n0", "n1"], [("n0", "n1", 1)]).replace(
        "connected(n0, n1,", "connected(n1, n1,").replace("int 0 to 9", "int -9 to 9").replace("n1, 1\n", "n1, -1\n"))
    eng = Engine(ast, 2)
    s = eng.new_game(0)
    expect(eng.evaluate(s, ast["invariants"][1]["expr"]) is True, "connected(x, x) without edges")
    s.counters[("on", "e0")] = 1
    try:
        eng.evaluate(s, ast["invariants"][0]["expr"]["left"])
        raise Fail("negative weight accepted")
    except RuleError as e:
        expect(e.code == "E3017", "negative weight gives %s" % e.code)


@check
def graph_function_table_of_8_7_through_the_dsl():
    # The examples of section 8.7, evaluated by the interpreter on the
    # board of section 7.5, not by a separate helper.
    rows = re.findall(r"^\| (none|`[a-z_0-9`, ]+`|all four) \| `(true|false)` \| (\d+) \|$",
                      SPEC.split("\n### 8.7 ", 1)[1].split("\n## 9. ", 1)[0], flags=re.M)
    expect(len(rows) == 5, "8.7 table rows: %d" % len(rows))
    _, ast = ast_of(SKETCH)
    eng = Engine(ast, 2)
    s = eng.new_game(0)
    lt = {"node": "comprehension", "callee": "longest_trail", "args": [],
          "body": {"node": "attr", "object": {"node": "name", "name": "r"}, "attr": "length"}, "var": "r",
          "over": {"node": "name", "name": "track"},
          "filter": {"node": "binary", "op": "==", "left": {"node": "call", "callee": "claimed_by",
                                                            "args": [{"node": "name", "name": "r"}]},
                     "right": {"node": "int", "value": 1}}}
    cn = dict(lt, callee="connected", body={"node": "name", "name": "r"},
              args=[{"node": "name", "name": "ashford"}, {"node": "name", "name": "corrin"}])
    for claimed, conn, longest in rows:
        names = eng.edge_types["track"] if claimed == "all four" else re.findall(r"`([a-z_0-9]+)`", claimed)
        for r in eng.edge_types["track"]:
            s.counters[("claimed_by", r)] = 1 if r in names else 0
        got = (eng.evaluate(s, cn), eng.evaluate(s, lt))
        expect(got == (conn == "true", int(longest)), "8.7 row %s: %s" % (claimed, got))


# ---------------------------------------------------------------------------
# 4. The sketch on the contract's data, against part 5 and part 3.
# ---------------------------------------------------------------------------

def have_ttr():
    return os.path.exists(TTR_MD) and os.path.exists(ttr_hand.DATA_PATH)


_TTR = {}


def ttr_engine(n):
    if "ast" not in _TTR:
        text = ttr_sketch.map_sketch(SKETCH, ttr_hand.load_data())
        raw, ast = ast_of(text)
        _TTR["text"], _TTR["raw"], _TTR["ast"] = text, raw, ast
    if n not in _TTR:
        _TTR[n] = Engine(_TTR["ast"], n)
    return _TTR[n]


def action_str(eng, a):
    """Section 12.1 text form."""
    _, name, combo = a
    params = eng.actions[name]["params"]
    if not params:
        return name
    def v(x):
        return ("true" if x else "false") if isinstance(x, bool) else str(x)
    return "%s(%s)" % (name, ", ".join("%s: %s" % (p["name"], v(x)) for p, x in zip(params, combo)))


def hand_str(a, eng):
    name, args = a
    return action_str(eng, (0, name, tuple(args)))


def faces(eng, s, z):
    out = []
    for c in s.zones[z]:
        kind, f = eng.face(c)
        out.append(f["face"] if kind == "train_card" else "%s_%s" % (f["a"], f["b"]))
    return out


def dsl_snapshot(eng, s):
    P = [Player(p) for p in range(1, s.n + 1)]
    return {
        "current": int(s.current), "step": eng.steps[s.step]["name"], "turns": s.turns,
        "score": [s.counters[("score", p)] for p in P],
        "trains_left": [s.counters[("trains_left", p)] for p in P],
        "hand": [len(s.zones[("hand", p)]) for p in P],
        "tickets": [len(s.zones[("tickets", p)]) for p in P],
        "claimed": sorted((r, s.counters[("claimed_by", r)]) for r in eng.edge_types["track"]
                          if s.counters[("claimed_by", r)]),
        "deck": len(s.zones[("train_deck", None)]), "discard": len(s.zones[("discard", None)]),
        "market": len(s.zones[("market", None)]), "market_faces": faces(eng, s, ("market", None)),
    }


def contract_vectors():
    text = open(TTR_MD, encoding="utf-8").read()
    part = text.split("\n## 5. ", 1)[1].split("\n## 6. ", 1)[0]
    kinds = {"losowy": "random", "pierwszy": "first", "ostatni": "last"}
    games = []
    for m in re.finditer(r"^\| (losowy|pierwszy|ostatni) \| (\d) \| (\d+) \| `(\w+)` \| (\d+) \| (\d+) \| ([−\d, ]+) \| ([\d, ]+) \|$",
                         part, flags=re.M):
        games.append({"driver": kinds[m.group(1)], "n": int(m.group(2)), "seed": int(m.group(3)),
                      "condition": m.group(4), "turns": int(m.group(5)), "actions": int(m.group(6)),
                      "score": [int(x.replace("−", "-")) for x in m.group(7).split(", ")],
                      "ranks": [int(x) for x in m.group(8).split(", ")]})
    details = {}
    for m in re.finditer(r"^\| (losowy|pierwszy), n = (\d), ziarno (\d+) \| ([\d, ]+) \| ([\d, ]+) \| ([\d, ]+) \| "
                         r"([\d, ]+) \| ([\d, ]+) \| (\d+) \| (\d+) \|$", part, flags=re.M):
        nums = [[int(x) for x in m.group(i).split(", ")] for i in range(4, 9)]
        details[(kinds[m.group(1)], int(m.group(2)), int(m.group(3)))] = {
            "route_points": nums[0], "tickets": nums[1], "trail": nums[2], "routes": nums[3], "trains": nums[4],
            "shuffles": int(m.group(9)), "resets": int(m.group(10))}
    return part, games, details


@check
def ttr_mapping_changes_only_data():
    # The mapped file keeps every rule line of the sketch and is valid.
    if not have_ttr():
        return
    eng = ttr_engine(2)
    expect(ttr_sketch.rule_lines(_TTR["text"]) == ttr_sketch.rule_lines(SKETCH), "mapping changed a rule line")
    expect(not validate(_TTR["raw"]), "mapped sketch: %s" % validate(_TTR["raw"]))
    # Contract 3.2: colors 0 - 95 in color order, locomotives 96 - 109, tickets after.
    d = ttr_hand.Data()
    expect([eng.face(i)[1]["face"] for i in range(110)] == [d.face(i) for i in range(110)], "card ids")
    expect([eng.face(110 + i)[1] for i in range(30)] ==
           [{"a": t["a"], "b": t["b"], "points": t["points"]} for t in d.tickets], "ticket ids")
    expect(len(eng.action_domain["claim_route"]) == 7000 and len(eng.action_domain["draw_face_up"]) == 10,
           "contract 3.7 candidate counts")


@check
def ttr_setup_vectors_of_5_1():
    # Contract part 5.1 on the sketch with the contract's data.
    if not have_ttr():
        return
    part, _, _ = contract_vectors()
    eng = ttr_engine(2)
    s = eng.new_game(42)
    P1, P2 = Player(1), Player(2)
    expect(s.zones[("hand", P1)] == [9, 42, 88, 103], "hand(1) ids %s" % s.zones[("hand", P1)])
    expect(faces(eng, s, ("hand", P1)) == ["black", "orange", "yellow", "locomotive"], "hand(1)")
    expect(s.zones[("hand", P2)] == [3, 15, 26, 54], "hand(2) ids %s" % s.zones[("hand", P2)])
    expect(faces(eng, s, ("market", None)) == ["green", "orange", "red", "white", "white"], "market")
    deck = faces(eng, s, ("train_deck", None))
    expect(len(deck) == 97 and deck[:5] == ["red", "orange", "orange", "green", "red"], "train_deck")
    expect(faces(eng, s, ("pending", P1)) == ["calgary_salt_lake_city", "houston_winnipeg", "new_york_seattle"],
           "pending(1) %s" % faces(eng, s, ("pending", P1)))
    expect(faces(eng, s, ("pending", P2)) == ["miami_toronto", "nashville_portland", "santa_fe_vancouver"], "pending(2)")
    td = faces(eng, s, ("ticket_deck", None))
    expect(len(td) == 24 and td[:3] == ["los_angeles_new_york", "phoenix_portland", "chicago_los_angeles"], "ticket_deck")
    la = [action_str(eng, a) for a in eng.legal_actions(s, P1)]
    row = re.search(r"^\| legalne akcje miejsca 1 \| (.*) \|$", part, flags=re.M).group(1)
    expect(la == re.findall(r"`([^`]+)`", row), "legal actions of seat 1: %s" % la)
    # "seat 1 picks the first legal action, seat 2 the last".
    s = eng.apply(s, eng.legal_actions(s, P1)[0], check=False)
    s = eng.apply(s, eng.legal_actions(s, P2)[-1], check=False)
    la = [action_str(eng, a) for a in eng.legal_actions(s, P1)]
    para = re.search(r"W pierwszej turze `main` miejsce 1 ma (\d+) legalne akcje; pierwsze to (.*?), …, (.*?); ostatnie to (.*?)\.\n",
                     part, flags=re.S)
    first = re.findall(r"`([^`]+)`", para.group(2))
    last = re.findall(r"`([^`]+)`", para.group(4))
    expect(len(la) == int(para.group(1)), "first main turn: %d legal actions" % len(la))
    expect(la[:len(first)] == first and la[-len(last):] == last, "first main turn: %s ... %s" % (la[:10], la[-3:]))
    expect(re.findall(r"`([^`]+)`", para.group(3))[0] in la, "the `...` entry")
    for n, seed, market, hand1, pend1 in ((3, 7, "black pink red white locomotive", "orange pink red locomotive",
                                           "chicago_santa_fe denver_el_paso new_york_seattle"),
                                          (4, 1, "green orange white yellow locomotive", "black green pink locomotive",
                                           "atlanta_san_francisco calgary_salt_lake_city duluth_houston"),
                                          (5, 0, "green pink pink pink white", "black green green red",
                                           "atlanta_montreal calgary_salt_lake_city miami_toronto")):
        e = ttr_engine(n)
        s = e.new_game(seed)
        got = (faces(e, s, ("market", None)), faces(e, s, ("hand", P1)), faces(e, s, ("pending", P1)))
        expect(got == (market.split(), hand1.split(), pend1.split()), "setup n=%d seed %d: %s" % (n, seed, got))
    # The same table as text, so that a change of part 5.1 is noticed here.
    for n, seed in ((3, 7), (4, 1), (5, 0)):
        expect(re.search(r"^\| %d, %d \|" % (n, seed), part, flags=re.M), "part 5.1 lost the row %d, %d" % (n, seed))


HOARD = ["draw_from_deck", "draw_face_up:locomotive", "draw_face_up", "keep_tickets", "draw_tickets", "claim_route", "pass"]


def hoard_picker(seed):
    """A driver that draws whenever it can and claims only when it must, so
    that the deck and the discards run empty, the market stays short and the
    deck is restocked from small discards (contract 3.4, U-2, U-3, U-9)."""
    bot = Xoshiro256StarStar.stream(seed, 1)

    def prio(a):
        _, name, combo = a
        return HOARD.index("draw_face_up:locomotive" if (name, combo) == ("draw_face_up", ("locomotive",)) else name)

    def pick(la):
        best = min(prio(a) for a in la)
        cands = [i for i, a in enumerate(la) if prio(a) == best]
        if HOARD[best] == "claim_route":
            return cands[bot.uniform(len(cands))]
        return cands[-1] if HOARD[best] == "keep_tickets" else cands[0]
    return pick


def run_ttr(eng, hand, driver, seed, compare):
    """Play the sketch (eng) and, when compare, ttr_hand in lockstep."""
    if driver == "hoard":
        by_list = hoard_picker(seed)
    else:
        by_count = pickers(seed)[driver]
        by_list = lambda la: by_count(len(la))  # noqa: E731
    eng.trace = []
    s = eng.new_game(seed)
    g = ttr_hand.Game(hand, eng.n, seed) if compare else None
    acts = 0
    while s.outcome is None:
        la = eng.legal_actions(s, s.current)
        if compare:
            snap = dsl_snapshot(eng, s)
            expect(snap == g.snapshot(), "seed %d %s n=%d action %d: state\n  dsl  %s\n  hand %s"
                   % (seed, driver, eng.n, acts, snap, g.snapshot()))
            mine = [action_str(eng, a) for a in la]
            theirs = [hand_str(a, eng) for a in g.legal()]
            if mine != theirs:
                diff = [(i, x, y) for i, (x, y) in enumerate(itertools.zip_longest(mine, theirs)) if x != y][:3]
                raise Fail("seed %d %s n=%d action %d step %s: legal lists differ (%d vs %d): %s"
                           % (seed, driver, eng.n, acts, snap["step"], len(mine), len(theirs), diff))
        i = by_list(la)
        s = eng.apply(s, la[i], check=False)
        if compare:
            g.apply(g.legal()[i])
        acts += 1
        if acts > 20_000:
            raise Fail("game does not end")
    if compare:
        expect(g.outcome == s.outcome, "outcome: dsl %s, hand %s" % (s.outcome, g.outcome))
        expect(dsl_snapshot(eng, s) == g.snapshot(), "final state differs")
    return s, acts


@check
def ttr_game_vectors_of_5_2():
    # Contract part 5.2: whole games with the three drivers. Every row is
    # run; the details table (route points, tickets, trail, routes, trains,
    # reshuffles, market replacements) for the two games it lists.
    if not have_ttr():
        return
    _, games, details = contract_vectors()
    expect(len(games) == 10 and len(details) == 2, "part 5.2: %d games, %d details" % (len(games), len(details)))
    rows = games if FULL else [g for g in games if (g["driver"], g["n"], g["seed"]) == ("random", 2, 1)]
    bad = []
    for g in rows:
        eng = ttr_engine(g["n"])
        t0 = time.time()
        s, acts = run_ttr(eng, None, g["driver"], g["seed"], compare=False)
        P = [Player(p) for p in range(1, g["n"] + 1)]
        got = {"condition": s.outcome["condition"], "turns": s.turns, "actions": acts,
               "score": [s.counters[("score", p)] for p in P], "ranks": s.outcome["ranks"]}
        want = {k: g[k] for k in got}
        if got != want:
            bad.append("%s n=%d seed %d: got %s, contract %s" % (g["driver"], g["n"], g["seed"], got, want))
        key = (g["driver"], g["n"], g["seed"])
        if key in details:
            d = details[key]
            claimed = [s.counters[("claimed_by", r)] for r in eng.edge_types["track"]]
            shuffles = sum(1 for ev in eng.trace if ev[0] == "shuffle" and ev[1] == ("train_deck", None)) - 1
            resets = sum(1 for ev in eng.trace if ev[0] == "move_all" and ev[1] == ("market", None))
            pts = ttr_hand.Data().points
            route_pts = [sum(pts[eng.edges[r]["fields"]["length"]] for r in eng.edge_types["track"]
                             if s.counters[("claimed_by", r)] == int(p)) for p in P]
            gotd = {"route_points": route_pts,
                    "tickets": [s.counters[("tickets_completed", p)] for p in P],
                    "trail": [s.counters[("trail_length", p)] for p in P],
                    "routes": [claimed.count(int(p)) for p in P],
                    "trains": [s.counters[("trains_left", p)] for p in P],
                    "shuffles": shuffles, "resets": resets}
            if gotd != d:
                bad.append("details %s: got %s, contract %s" % (key, gotd, d))
        if "-v" in sys.argv:
            print("    %s n=%d seed %d: %d actions, %.1fs" % (g["driver"], g["n"], g["seed"], acts, time.time() - t0))
    expect(not bad, "\n    ".join(bad))


@check
def ttr_hand_reproduces_the_vectors_of_part_5():
    # The hand-coded reading of part 3 must agree with part 5 before it can
    # judge the sketch.
    if not have_ttr():
        return
    _, games, _ = contract_vectors()
    d = ttr_hand.Data()
    bad = []
    for gv in games:
        g = ttr_hand.Game(d, gv["n"], gv["seed"])
        pick = pickers(gv["seed"])[gv["driver"]]
        acts = 0
        while g.outcome is None:
            la = g.legal()
            g.apply(la[pick(len(la))])
            acts += 1
        got = {"condition": g.outcome["condition"], "turns": g.turns, "actions": acts,
               "score": [g.score[p] for p in g.players()], "ranks": g.outcome["ranks"]}
        want = {k: gv[k] for k in got}
        if got != want:
            bad.append("%s n=%d seed %d: got %s, contract %s" % (gv["driver"], gv["n"], gv["seed"], got, want))
    expect(not bad, "\n    ".join(bad))


@check
def ttr_sketch_and_contract_agree_decision_by_decision():
    # Contract 3.12 points 1 - 3: at every decision the full list of legal
    # actions and the state snapshot, at the end outcome and counters, for
    # the sketch on the contract's data against ttr_hand.py.
    if not have_ttr():
        return
    hand = ttr_hand.Data()
    if FULL:
        plan = [("random", n, seed) for n in (2, 3, 4, 5) for seed in range(100, 104)]
        plan += [("first", 2, 1), ("first", 4, 42), ("last", 3, 2), ("last", 5, 4)]
        plan += [("hoard", n, 0) for n in (2, 3, 4, 5)]
    else:
        plan = [("random", 2, 100), ("random", 4, 100)]
    for driver, n, seed in plan:
        run_ttr(ttr_engine(n), hand, driver, seed, compare=True)


# ---------------------------------------------------------------------------
# 5. The static checks of the tools on the new constructs (part 1 of the
#    review of US-207): what rsm_validate.py detects, and, with --strict,
#    the rows of section 14.1 it does not detect yet.
# ---------------------------------------------------------------------------

def _sk(old, new):
    assert SKETCH.count(old) == 1, old
    return SKETCH.replace(old, new)


TURN_END = "    on: turn_end\n    effect {\n      drawn = 0"
DETECTED = [
    ("E2024", "`otherwise` repeats a `choose` name",
     _sk("choose: draw_face_up, draw_from_deck, claim_route, draw_tickets\n",
         "choose: draw_face_up, draw_from_deck, claim_route, draw_tickets, pass\n")),
    ("E2040", "count with a pattern that is a zone", _sk("count(market, train_card(face)) > 0", "count(market, market) > 0")),
    ("E2009", "`at` with one argument", _sk("move at(pending(actor), 3) to", "move at(pending(actor)) to")),
    ("E2006", "predeclared `at` declared", _sk("counter drawn:", "counter at:").replace("drawn", "at")),
    ("E2006", "predeclared `parallel` declared", _sk("counter passes:", "counter parallel:").replace("passes", "parallel")),
    ("E2007", "procedure parameter hides a zone", _sk("procedure draw_card(p: player)", "procedure draw_card(market: player)")),
    ("E2009", "`do` with too many arguments", _sk("do draw_card(actor)", "do draw_card(actor, actor)")),
    ("E2016", "`move x to bottom of` an unordered zone",
     _sk("move at(pending(actor), 3) to tickets(actor)", "move at(pending(actor), 3) to bottom of tickets(actor)")),
    ("E2012", "`actor` in a procedure", _sk("count(train_deck) == 0 and count(discard) == 0 {",
                                            "count(train_deck) == 0 and count(hand(actor)) == 0 {")),
    ("E2015", "`move N` of a card kind without its fields",
     _sk("move 1 train_card(face) from market to hand(actor)", "move 1 ticket from market to hand(actor)")),
    ("E2009", "pattern with some but not all fields",
     _sk("count(market, train_card(locomotive)) >= locomotive_limit", "count(market, ticket(ashford)) >= 3")),
    ("E2046", "`move x to z` with a local bound to an int",
     _sk("      if keep_3 {\n        move at(pending(actor), 3)", "      let x = 3\n      if keep_3 {\n        move x")),
    ("E2041", "procedures in a two-cycle", _sk("  procedure restock_deck {\n    if", "  procedure restock_deck {\n    do fill_market\n    if")),
]
# Rows of section 14.1 (and 7.10) that rsm_validate.py does not check yet.
GAPS = [
    ("E2009", "`turn_end` with an argument (7.10)", _sk(TURN_END, TURN_END.replace("turn_end", "turn_end(market)"))),
    ("E2038", "`emptied` without a zone (7.10); before US-207 a parse error",
     _sk(TURN_END, TURN_END.replace("turn_end", "emptied"))),
    ("E2041", "a table that reaches itself (14.1 Procedures)", _sk("    4: 8\n", "    4: track_points(1)\n")),
    ("E2008", "`longest_trail` over a set that is not edges (8.7)",
     _sk("longest_trail(r.length for r in track if", "longest_trail(r for r in 1 to 3 if")),
    ("E2008", "`connected` over nodes (8.7)",
     _sk("connected(t.a, t.b, r for r in track if claimed_by(r) == seat(p))", "connected(t.a, t.b, r for r in town if true)")),
    ("E2008", "a step guard that is not bool (14.1 Turn)", _sk("when: count(pending(actor)) > 0", "when: count(pending(actor))")),
    ("E2008", "a pattern value of the wrong type (8.6)",
     _sk("count(market, train_card(locomotive)) >= locomotive_limit", "count(market, train_card(3)) >= 3")),
    ("E2008", "a `faces` value of the wrong type (7.4)", _sk("ashford, dunmore, 9", "ashford, red, 9")),
    ("E2021", "`move x to z` in `final` (7.12)",
     _sk("        trail_bonus(p) = 1\n", "        trail_bonus(p) = 1\n        move top(train_deck) to discard\n")),
    ("E2010", "an unknown edge field (8.5)", _sk("locomotives <= route.length", "locomotives <= route.points")),
]


@check
def validator_detects_mutations_of_the_new_constructs():
    # US-207 D-6: more mutations of the sketch than check_spec.py has.
    missed = []
    # Fix round of US-207: rsm_validate.py now detects the former GAPS too,
    # so they run without --strict.
    for code, what, text in DETECTED + GAPS:
        codes = [c for c, _ in validate(parse(text.encode()))]
        if code not in codes:
            missed.append("%s (%s): got %s" % (what, code, codes))
    expect(not missed, "not detected:\n    " + "\n    ".join(missed))


def main():
    verbose = "-v" in sys.argv
    only = None
    if "-k" in sys.argv:
        only = sys.argv[sys.argv.index("-k") + 1]
    failed = 0
    ran = 0
    t0 = time.time()
    for f in CHECKS:
        if only and only not in f.__name__:
            continue
        ran += 1
        t = time.time()
        try:
            f()
            if verbose:
                print("ok    %s (%.1fs)" % (f.__name__, time.time() - t))
        except Fail as e:
            failed += 1
            print("FAIL  %s\n    %s" % (f.__name__, e))
        except Exception:
            failed += 1
            print("ERROR %s\n%s" % (f.__name__, traceback.format_exc()))
    print("%d checks, %d failed, %.1fs" % (ran, failed, time.time() - t0))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
