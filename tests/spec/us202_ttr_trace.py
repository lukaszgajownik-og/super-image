# US-202 E-2 E-4 N-1: decision-by-decision traces of Ticket to Ride games
# played by the independent Python readings of the contract
# (docs/games/ticket-to-ride.md, part 3): tests/spec/ttr_hand.py (tester of
# US-207) and, with --cross, tests/spec/ttr_contract/ttr_contract.py (author
# of the contract) in lockstep. The Rust test
# reference/ticket-to-ride/tests/us202_differential.rs replays each trace on
# the reference implementation (rs-reference-ttr) and compares, at every
# decision, the full list of legal actions (order included) and, after every
# action, the snapshot of contract 3.12 plus the hidden zones.
#
# Written by the tester of US-202 from the contract only, without reading
# reference/ticket-to-ride/src/. Private test data (US-206): never publish.
# Standard library only; run with `python3 -I`.
#
# Usage:
#   python3 -I tests/spec/us202_ttr_trace.py [--cross] GAME...
# GAME is `driver/n/seed/max_turns/cards_per_draw`, e.g. `random/4/42/1000/2`,
# or a sweep `driver/n/seed_from..seed_to/max_turns/cards_per_draw`.
#
# Drivers (all deterministic from the seed; the trace records the chosen
# index, so the Rust side never reimplements them):
#   random      uniform(len) on stream 1 of the seed (contract 5.2)
#   first       index 0 (contract 5.2)
#   last        last index (contract 5.2)
#   hoard       hamster: draws from the deck, then from the market, keeps
#               every ticket and draws tickets while it can; claims only when
#               nothing else is legal. Empties the deck, the discard pile and
#               the ticket deck; reaches `pass` and stalemates.
#   hoard_claim hamster that claims the longest route it can pay as soon as
#               it can, so that cards cycle through the discard pile
#               (reshuffles, market resets); otherwise draws.
#   mixed       hoard with probability 1/2, otherwise uniform (stream 1)
#   split-A-B   seat 1 plays driver A, the other seats driver B (B on the
#               streams of seed + 1); e.g. split-hoard_claim-hoard starves
#               seat 1, which then has to `pass`
#
# cards_per_draw != 2 is NOT fixed by the contract (orchestrator decision 1
# only names the parameter). This script reads it as: a drawing turn takes up
# to `cards_per_draw` cards; a face-up locomotive may only be the first card
# and then ends the turn; every later card follows the rules of the second
# card (`second_draw`); the turn also ends when `can_draw_second()` is false.
#
# Output: one JSON object per line.
#   {"t": "game", "driver", "n", "seed", "max_turns", "cards_per_draw"}
#   {"t": "setup", "snap": SNAP}
#   {"t": "decide", "legal": [TEXT...], "pick": i, "act": ACTION_JSON}
#   {"t": "after", "snap": SNAP}
#   {"t": "end", "final": FINAL}
#   {"t": "stats", ...}   coverage counters of the whole run (last line)

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True

import ttr_hand  # noqa: E402
from rsm_rng import Xoshiro256StarStar  # noqa: E402

DATA = ttr_hand.Data()
ROUTE_ORDER = [r["id"] for r in DATA.routes]
ROUTE_LEN = {r["id"]: r["length"] for r in DATA.routes}


# -- action forms (spec 12.1, contract 3.7) ----------------------------------

def act_args(a):
    name, args = a
    if name == "draw_face_up":
        return [("face", args[0])]
    if name == "claim_route":
        return [("route", args[0]), ("face", args[1]), ("locomotives", args[2])]
    if name == "keep_tickets":
        return [("keep_1", args[0]), ("keep_2", args[1]), ("keep_3", args[2])]
    return []


def fmt_value(x):
    return ("true" if x else "false") if isinstance(x, bool) else str(x)


def text(a):
    args = act_args(a)
    if not args:
        return a[0]
    return a[0] + "(" + ", ".join("%s: %s" % (k, fmt_value(x)) for k, x in args) + ")"


def act_json(player, a):
    return {"player": player, "action": a[0], "args": {k: x for k, x in act_args(a)}}


def contract_text(a):
    name, args = a
    if not args:
        return name
    return name + "(" + ", ".join("%s: %s" % (k, fmt_value(x)) for k, x in args.items()) + ")"


# -- the variant cards_per_draw (outside the contract) ------------------------

class Game(ttr_hand.Game):
    def __init__(self, data, n, seed, max_turns=1000, cards_per_draw=2):
        super().__init__(data, n, seed, max_turns)
        self.cpd = cards_per_draw
        self.drawn = 0
        self.actions = 0

    def apply(self, action):
        self.actions += 1
        if self.cpd == 2 or action[0] not in ("draw_face_up", "draw_from_deck"):
            super().apply(action)
            if self.step != "second_draw":
                self.drawn = 0
            return
        # Variant: same effects as the contract, different turn flow.
        assert action in self.legal(), action
        name, args = action
        p = self.current
        if name == "draw_face_up":
            self.take(self.market, args[0], self.hand[p])
            self.refill_market()
            loco_first = args[0] == "locomotive"
        else:
            self.draw_one(self.hand[p])
            loco_first = False
        self.passes = 0
        self.drawn += 1
        if not loco_first and self.drawn < self.cpd and self.can_draw_second():
            self.step = "second_draw"
        else:
            self.drawn = 0
            self.turns += 1
            if self.end_turn == 0 and self.trains_left[p] <= 2:
                self.end_turn = self.turns + self.n
            self.current = p % self.n + 1
            self.step = "choose_tickets" if self.turns < self.n else "main"
        for cond, holds in (("final_round", self.end_turn > 0 and self.turns >= self.end_turn),
                            ("stalemate", self.passes >= self.n),
                            ("turn_limit", self.turns >= self.max_turns)):
            if holds:
                self.final_scoring(cond)
                break


def snap(g):
    return {
        "current": g.current, "step": g.step, "turns": g.turns,
        "score": [g.score[p] for p in g.players()],
        "trains_left": [g.trains_left[p] for p in g.players()],
        "hand": [len(g.hand[p]) for p in g.players()],
        "tickets": [len(g.tickets[p]) for p in g.players()],
        "claimed": [[r, g.claimed_by[r]] for r in ROUTE_ORDER if g.claimed_by[r]],
        "deck": len(g.deck), "discard": len(g.discard), "market": len(g.market),
        "market_faces": [DATA.face(c) for c in g.market],
        # Hidden zones (stronger than 3.12; they decide every later draw).
        "hand_faces": [[DATA.face(c) for c in g.hand[p]] for p in g.players()],
        "pending": [[DATA.ticket(t)["id"] for t in g.pending[p]] for p in g.players()],
        "kept": [[DATA.ticket(t)["id"] for t in g.tickets[p]] for p in g.players()],
        "deck_faces": [DATA.face(c) for c in g.deck],
        "discard_faces": [DATA.face(c) for c in g.discard],
        "ticket_deck": [DATA.ticket(t)["id"] for t in g.tdeck],
        "end_turn": g.end_turn, "passes": g.passes,
        "shuffles": g.shuffles, "resets": g.resets,
    }


def final(g):
    return {
        "condition": g.outcome["condition"], "ranks": g.outcome["ranks"],
        "score": [g.score[p] for p in g.players()],
        "route_points": [g.route_points[p] for p in g.players()],
        "tickets_completed": [g.tickets_completed[p] for p in g.players()],
        "longest_path": [g.longest_path[p] for p in g.players()],
        "longest_bonus": [g.longest_bonus[p] for p in g.players()],
        "turns": g.turns, "actions": g.actions,
        "shuffles": g.shuffles, "resets": g.resets,
    }


# -- drivers -----------------------------------------------------------------

def hoard_pick(legal, claim_first):
    names = [a[0] for a in legal]
    if names[0] == "keep_tickets":
        return len(legal) - 1  # keep every ticket
    if claim_first:
        claims = [i for i, a in enumerate(legal) if a[0] == "claim_route"]
        if claims:
            # longest route, then the last payment of it
            return max(claims, key=lambda i: (ROUTE_LEN[legal[i][1][0]], i))
    for want in ("draw_from_deck", "draw_face_up", "draw_tickets"):
        if want in names:
            if want == "draw_face_up":
                # prefer a colour, take a locomotive only if alone
                cand = [i for i, a in enumerate(legal) if a[0] == want]
                colours = [i for i in cand if legal[i][1][0] != "locomotive"]
                return (colours or cand)[0]
            return names.index(want)
    return len(legal) - 1  # a claim (last payment) or pass


def make_driver(kind, seed):
    bot = Xoshiro256StarStar.stream(seed, 1)
    if kind.startswith("split-"):
        # split-A-B: seat 1 plays A, every other seat plays B
        _, a, b = kind.split("-")
        first, rest = make_driver(a, seed), make_driver(b, seed + 1)
        return lambda legal, seat: (first if seat == 1 else rest)(legal, seat)

    def pick(legal, seat):
        k = len(legal)
        if kind == "random":
            return bot.uniform(k)
        if kind == "first":
            return 0
        if kind == "last":
            return k - 1
        if kind == "hoard":
            return hoard_pick(legal, False)
        if kind == "hoard_claim":
            return hoard_pick(legal, True)
        if kind == "mixed":
            if bot.uniform(2) == 0:
                return hoard_pick(legal, False)
            return bot.uniform(k)
        raise SystemExit("unknown driver %r" % kind)
    return pick


# -- the contract author's reading, for --cross -------------------------------

_CONTRACT = None


def contract_module():
    global _CONTRACT
    if _CONTRACT is None:
        import importlib.util
        saved = list(sys.argv)
        sys.argv = [saved[0], ROOT]
        spec = importlib.util.spec_from_file_location(
            "ttr_contract", os.path.join(HERE, "ttr_contract", "ttr_contract.py"))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        sys.argv = saved
        _CONTRACT = mod
    return _CONTRACT


def check_cross(cg, g, legal_texts, where):
    cl = cg.legal(cg.current)
    if [contract_text(a) for a in cl] != legal_texts:
        raise SystemExit("ttr_hand and ttr_contract disagree on legal actions at %s" % where)
    mine = snap(g)
    theirs = {
        "current": cg.current, "step": cg.step, "turns": cg.turns,
        "score": [cg.score[p] for p in g.players()],
        "trains_left": [cg.trains[p] for p in g.players()],
        "deck": len(cg.deck), "discard": len(cg.discard), "market": len(cg.market),
    }
    if any(mine[k] != v for k, v in theirs.items()):
        raise SystemExit("ttr_hand and ttr_contract disagree on state at %s" % where)
    return cl


# -- main --------------------------------------------------------------------

def parse_games(argv):
    games = []
    for spec in argv:
        parts = spec.split("/")
        if len(parts) != 5:
            raise SystemExit("bad game spec %r" % spec)
        drv, n, seeds, mt, cpd = parts
        if ".." in seeds:
            lo, hi = seeds.split("..")
            seed_list = range(int(lo), int(hi) + 1)
        else:
            seed_list = [int(seeds)]
        for s in seed_list:
            games.append((drv, int(n), s, int(mt), int(cpd)))
    return games


def emit(obj):
    sys.stdout.write(json.dumps(obj, separators=(",", ":")))
    sys.stdout.write("\n")


def main(argv):
    cross = False
    if argv and argv[0] == "--cross":
        cross, argv = True, argv[1:]
    stats = {"games": 0, "decisions": 0, "max_legal": 0, "pass": 0,
             "conditions": {}, "shuffles": 0, "resets": 0, "partial_market": 0,
             "deck_and_discard_empty": 0, "ticket_deck_empty": 0,
             "multi_shuffle_actions": 0, "cross_games": 0,
             "reset_cap_hit": 0, "keep_from_fewer_than_3": 0,
             "twins_both_claimed": 0, "draw_ends_turn_early": 0}
    for drv, n, seed, mt, cpd in parse_games(argv):
        g = Game(DATA, n, seed, mt, cpd)
        cg = None
        if cross and cpd == 2:
            cg = contract_module().Game(n, seed, mt)
            stats["cross_games"] += 1
        pick = make_driver(drv, seed)
        emit({"t": "game", "driver": drv, "n": n, "seed": seed,
              "max_turns": mt, "cards_per_draw": cpd})
        emit({"t": "setup", "snap": snap(g)})
        step = 0
        while g.outcome is None:
            legal = g.legal()
            assert legal, "no legal action in a live state"
            texts = [text(a) for a in legal]
            cl = None
            if cg is not None:
                cl = check_cross(cg, g, texts, "%s/%d/%d step %d" % (drv, n, seed, step))
            i = pick(legal, g.current)
            a = legal[i]
            emit({"t": "decide", "legal": texts, "pick": i, "act": act_json(g.current, a)})
            before = g.shuffles
            resets_before = g.resets
            pending_before = len(g.pending[g.current])
            step_before = g.step
            g.apply(a)
            if cg is not None:
                cg.apply(cg.current, cl[i])
            s = snap(g)
            emit({"t": "after", "snap": s})
            stats["decisions"] += 1
            stats["max_legal"] = max(stats["max_legal"], len(legal))
            stats["pass"] += a[0] == "pass"
            stats["multi_shuffle_actions"] += g.shuffles - before >= 2
            stats["partial_market"] += s["market"] < 5
            stats["deck_and_discard_empty"] += s["deck"] == 0 and s["discard"] == 0
            stats["ticket_deck_empty"] += not s["ticket_deck"]
            stats["reset_cap_hit"] += g.resets - resets_before >= 3
            stats["keep_from_fewer_than_3"] += a[0] == "keep_tickets" and pending_before < 3
            stats["draw_ends_turn_early"] += (
                step_before == "main" and a[0] in ("draw_face_up", "draw_from_deck")
                and not (a[0] == "draw_face_up" and a[1][0] == "locomotive")
                and g.step != "second_draw" and cpd > 1)
            step += 1
        stats["twins_both_claimed"] += sum(
            1 for r in DATA.routes
            if r["twin"] is not None and r["id"] < r["twin"]
            and g.claimed_by[r["id"]] and g.claimed_by[r["twin"]])
        f = final(g)
        if cg is not None:
            co = cg.outcome
            if (co["condition"], co["ranks"], [cg.score[p] for p in g.players()]) != (
                    f["condition"], f["ranks"], f["score"]):
                raise SystemExit("ttr_hand and ttr_contract disagree on the outcome of %s/%d/%d" % (drv, n, seed))
        emit({"t": "end", "final": f})
        stats["games"] += 1
        c = f["condition"]
        stats["conditions"][c] = stats["conditions"].get(c, 0) + 1
        stats["shuffles"] += g.shuffles
        stats["resets"] += g.resets
    emit({"t": "stats", **stats})


if __name__ == "__main__":
    main(sys.argv[1:])
