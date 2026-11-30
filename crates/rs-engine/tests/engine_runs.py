#!/usr/bin/env python3
# US-106 E-1 E-7 N-1: plays games with the independent interpreters of the
# spec checker in tests/spec/ and exports the runs as JSON, for the engine
# test crates/rs-engine/tests/us106_python.rs.
#
#   python3 -I crates/rs-engine/tests/engine_runs.py > crates/rs-engine/tests/data/engine_runs.json
#
# Each run is a game file, a player count, param overrides, a seed and a
# policy that picks among the legal actions: "first", or "random" (index
# uniform(len) of stream 1 of the seed, section 11.2; the engine never uses
# stream 1). For every state of the run (after setup, then after each
# action) the export holds the legal actions of the current player in
# canonical order (section 10.3), the chosen action (section 12.1) and a
# digest of the whole state (section 10.1); for the runs marked "full" also
# the full state and the violated invariants (section 7.13), for the others
# the full state of the first three states and of the last one. Observations (section 12.2) come from
# rsm_engine.py, the outcome (section 12.3) from both.
#
# The runs are played by rsm_exec.py (the US-207 interpreter). Nim and War
# are also played by rsm_engine.py (the US-101 mini engine), and the
# script fails if the two interpreters disagree on any state. Neither was
# written with the Rust engine in view. Standard library only.

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, os.path.join(ROOT, "tests", "spec"))  # `python3 -I` does not add it
sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout

import rsm_engine  # noqa: E402
import rsm_exec  # noqa: E402
from rsm_parser import parse, strip_trivia  # noqa: E402
from rsm_rng import Xoshiro256StarStar  # noqa: E402

NIM = "games/nim/nim.rsm"
WAR = "games/war/war.rsm"
FEATURES = "crates/rs-engine/tests/data/features.rsm"

# (game, players, overrides, seed, policy, full states)
RUNS = (
    [(NIM, 2, {}, seed, "random", True) for seed in range(8)]
    + [(NIM, 2, {"left_size": 7, "middle_size": 9, "right_size": 11, "max_take": 4}, seed, "random", True)
       for seed in (100, 101)]
    + [(WAR, 2, {}, seed, "first", False) for seed in (0, 1, 42)]
    + [(WAR, 2, {"max_turns": 40}, 7, "first", True)]
    + [(FEATURES, 2, {}, seed, "random", seed < 3) for seed in range(6)]
    + [(FEATURES, 3, {}, seed, "random", seed < 9) for seed in range(6, 12)]
    + [(FEATURES, 3, {"hand_size": 1, "top_rank": 9, "bonus_on": False, "target": 40}, seed, "random", seed == 20)
       for seed in (20, 21, 22)]
    + [(FEATURES, 2, {"hand_size": 2, "top_rank": 3, "target": 100}, seed, "random", seed == 30) for seed in (30, 31)]
)


def read(rel):
    with open(os.path.join(ROOT, rel), "rb") as f:
        return f.read()


def plain(v):
    """A value in the JSON encoding of section 12.1."""
    if isinstance(v, bool) or v is None or isinstance(v, str):
        return v
    return int(v)


def key_text(k):
    if k is None:
        return "-"
    if isinstance(k, bool):
        return "true" if k else "false"
    if isinstance(k, str):
        return k
    return str(int(k))


def fnv1a64(text):
    h = 0xCBF29CE484222325
    for b in text.encode("utf-8"):
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return "%016x" % h


def outcome_json(o):
    if o is None:
        return None
    return {"condition": o["condition"], "key": plain(o["key"]), "ranks": [int(r) for r in o["ranks"]]}


def state_json(eng, s):
    return {
        "current": int(s.current),
        "step": eng.steps[s.step]["name"],
        "turns": int(s.turns),
        "rng": [int(w) for w in s.rng.s],
        "zones": [[z, plain(k), [int(c) for c in s.zones[(z, k)]]] for z, k in eng.zone_instances],
        "counters": [[c, plain(k), int(s.counters[(c, k)])] for c, k in eng.counter_instances],
        "outcome": outcome_json(s.outcome),
    }


def digest(st):
    """FNV-1a 64 of a canonical text of the state; us106_python.rs builds
    the same text from the engine's StateSnapshot."""
    parts = [
        "c=%d" % st["current"],
        "s=%s" % st["step"],
        "t=%d" % st["turns"],
        "r=%s" % ",".join(str(w) for w in st["rng"]),
        "z=%s" % "|".join("%s/%s:%s" % (z, key_text(k), ",".join(str(i) for i in ids)) for z, k, ids in st["zones"]),
        "k=%s" % "|".join("%s/%s:%d" % (c, key_text(k), v) for c, k, v in st["counters"]),
    ]
    o = st["outcome"]
    parts.append("o=-" if o is None else "o=%s/%s/%s" % (o["condition"], key_text(o["key"]),
                                                           ",".join(str(r) for r in o["ranks"])))
    return fnv1a64(";".join(parts))


def action_json(eng, action):
    player, name, combo = action
    params = eng.actions[name]["params"]
    return {"player": int(player), "action": name,
            "args": {p["name"]: plain(v) for p, v in zip(params, combo)}}


def mini_state(s):
    """The parts of a rsm_engine.py state that rsm_exec.py also has."""
    return {
        "current": int(s.current), "turns": int(s.turns), "rng": [int(w) for w in s.rng.s],
        "zones": {"%s/%s" % (z, key_text(k)): list(v) for (z, k), v in s.zones.items()},
        "counters": {"%s/%s" % (c, key_text(k)): v for (c, k), v in s.counters.items()},
        "outcome": outcome_json(s.outcome),
    }


def exec_view(eng, s):
    return {
        "current": int(s.current), "turns": int(s.turns), "rng": [int(w) for w in s.rng.s],
        "zones": {"%s/%s" % (z, key_text(k)): [int(c) for c in s.zones[(z, k)]] for z, k in eng.zone_instances},
        "counters": {"%s/%s" % (c, key_text(k)): int(s.counters[(c, k)]) for c, k in eng.counter_instances},
        "outcome": outcome_json(s.outcome),
    }


def play(game, players, overrides, seed, policy, full):
    ast = strip_trivia(parse(read(game)))
    eng = rsm_exec.Engine(ast, players, dict(overrides))
    s = eng.new_game(seed)
    mini = None
    if game in (NIM, WAR):
        mini = rsm_engine.Engine(ast)
        ms = mini.new_game(players, seed, dict(overrides))
    bot = Xoshiro256StarStar.stream(seed, 1)
    steps = []
    observations = []
    while True:
        st = state_json(eng, s)
        if mini is not None:
            if mini_state(ms) != exec_view(eng, s):
                raise SystemExit("%s seed %d: rsm_engine and rsm_exec disagree at step %d" % (game, seed, len(steps)))
            if len(steps) == 0 or s.outcome is not None:
                for p in range(1, players + 1):
                    observations.append({"step": len(steps), "player": p, "observation": mini.observation(ms, p)})
        legal = [] if s.outcome is not None else eng.legal_actions(s, s.current)
        legal_json = [action_json(eng, a) for a in legal]
        if mini is not None and s.outcome is None and mini.legal_actions(ms, int(s.current)) != legal_json:
            raise SystemExit("%s seed %d: legal actions disagree at step %d" % (game, seed, len(steps)))
        entry = {"legal_count": len(legal), "digest": digest(st)}
        if full:
            entry["legal"] = legal_json
            entry["invariants"] = eng.check_invariants(s)
        if full or len(steps) < 3 or not legal:
            entry["state"] = st
        steps.append(entry)
        if not legal:
            break
        i = 0 if policy == "first" else bot.uniform(len(legal))
        if full:
            entry["chosen"] = legal_json[i]
        s = eng.apply(s, legal[i])
        if mini is not None:
            ms = mini.apply(ms, legal_json[i])
    if s.outcome is None:
        raise SystemExit("%s seed %d: no legal action at step %d" % (game, seed, len(steps)))
    return {
        "game": game,
        "players": players,
        "overrides": overrides,
        "seed": seed,
        "policy": policy,
        "steps": steps,
        "observations": observations,
        "outcome": outcome_json(s.outcome),
        "turns": int(s.turns),
    }


def main():
    # One run per line, so that a change shows which runs it touches.
    runs = [json.dumps(play(*r), sort_keys=True, separators=(",", ":")) for r in RUNS]
    sys.stdout.write('{"runs":[\n' + ",\n".join(runs) + "\n]}\n")


if __name__ == "__main__":
    main()
