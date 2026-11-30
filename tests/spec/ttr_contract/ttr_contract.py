# Independent executable reading of docs/games/ticket-to-ride.md (contract
# section 3), used only to compute the control vectors of that document.
# Standard library only. Usage: python3 -I ttr_contract.py <repo root>
import json
import os
import sys
from itertools import product

ROOT = sys.argv[1]
sys.path.insert(0, os.path.join(ROOT, "tests", "spec"))
sys.dont_write_bytecode = True
from rsm_rng import Xoshiro256StarStar, rules_stream  # noqa: E402

DATA = json.load(open(os.path.join(ROOT, "docs", "games", "ticket-to-ride.data.json"), encoding="utf-8"))
C = DATA["constants"]
COLORS = DATA["colors"]
FACES = DATA["card_faces"]
ROUTES = DATA["routes"]
TICKETS = DATA["tickets"]
RIDX = {r["id"]: r["index"] for r in ROUTES}
POINTS = {int(k): v for k, v in DATA["route_points"].items()}
N_CARDS = 8 * C["cards_per_color"] + C["locomotives"]  # 110
T0 = N_CARDS  # first ticket id


def face(cid):
    if cid < 8 * C["cards_per_color"]:
        return COLORS[cid // C["cards_per_color"]]
    if cid < N_CARDS:
        return "locomotive"
    return TICKETS[cid - T0]["id"]


def ins(zone, cid):
    zone.append(cid)
    zone.sort()


class Game:
    def __init__(self, n, seed, max_turns=C["max_turns_default"]):
        assert 2 <= n <= 5
        self.n, self.max_turns = n, max_turns
        self.rng = rules_stream(seed)
        self.deck = list(range(N_CARDS))
        self.market, self.discard = [], []
        self.hand = {p: [] for p in range(1, n + 1)}
        self.tdeck = list(range(T0, T0 + len(TICKETS)))
        self.pending = {p: [] for p in range(1, n + 1)}
        self.tickets = {p: [] for p in range(1, n + 1)}
        self.trains = {p: C["trains_per_player"] for p in range(1, n + 1)}
        self.score = {p: 0 for p in range(1, n + 1)}
        self.owner = [0] * len(ROUTES)
        self.current, self.step, self.turns = 1, "choose_tickets", 0
        self.end_turn, self.passes = 0, 0
        self.outcome = None
        self.actions = 0
        self.reshuffles = 0
        self.market_resets = 0
        # setup (contract 3.5)
        self.rng.shuffle(self.deck)
        self.rng.shuffle(self.tdeck)
        for _ in range(C["initial_hand"]):
            for p in range(1, n + 1):
                self.draw_one(self.hand[p])
        self.refill_market()
        for _ in range(C["initial_tickets"]):
            for p in range(1, n + 1):
                ins(self.pending[p], self.tdeck.pop(0))

    # contract 3.4
    def draw_one(self, dest):
        if not self.deck and self.discard:
            self.deck = sorted(self.discard)
            self.discard = []
            self.rng.shuffle(self.deck)
            self.reshuffles += 1
        if self.deck:
            ins(dest, self.deck.pop(0))
            return True
        return False

    def fill(self):
        while len(self.market) < C["market_size"] and (self.deck or self.discard):
            self.draw_one(self.market)

    def locos(self, zone):
        return sum(1 for c in zone if face(c) == "locomotive")

    def refill_market(self):
        self.fill()
        resets = 0
        while self.locos(self.market) >= C["market_locomotive_limit"] and resets < C["market_max_resets"]:
            for c in self.market:
                ins(self.discard, c)
            self.market = []
            resets += 1
            self.market_resets += 1
            self.fill()

    def has_face(self, zone, f, k=1):
        return sum(1 for c in zone if face(c) == f) >= k

    def take_face(self, src, dst, f, k):
        for _ in range(k):
            c = min(c for c in src if face(c) == f)
            src.remove(c)
            ins(dst, c)

    def can_second(self):
        return bool(self.deck or self.discard or any(face(c) != "locomotive" for c in self.market))

    # contract 3.7
    def claim_ok(self, p, r, f, k, cnt=None):
        if cnt is None:
            cnt = {}
            for c in self.hand[p]:
                cnt[face(c)] = cnt.get(face(c), 0) + 1
        if self.owner[r["index"]] != 0:
            return False
        if r["twin"] is not None:
            tw = self.owner[RIDX[r["twin"]]]
            if self.n < C["double_routes_min_players"]:
                if tw != 0:
                    return False
            elif tw == p:
                return False
        L = r["length"]
        if self.trains[p] < L or k > L:
            return False
        if f == "locomotive":
            if k != L:
                return False
        else:
            if k >= L:
                return False
            if r["color"] != "gray" and r["color"] != f:
                return False
            if cnt.get(f, 0) < L - k:
                return False
        return cnt.get("locomotive", 0) >= k

    def legal(self, p):
        if self.outcome is not None or p != self.current:
            return []
        out = []
        if self.step == "choose_tickets":
            m = len(self.pending[p])
            need = C["initial_keep_min"] if self.turns < self.n else C["keep_min"]
            for bits in product([False, True], repeat=3):
                if any(b and i >= m for i, b in enumerate(bits)):
                    continue
                if sum(bits) < need:
                    continue
                out.append(("keep_tickets", {"keep_1": bits[0], "keep_2": bits[1], "keep_3": bits[2]}))
            return out
        second = self.step == "second_draw"
        for f in FACES:
            if second and f == "locomotive":
                continue
            if self.has_face(self.market, f):
                out.append(("draw_face_up", {"face": f}))
        if self.deck or self.discard:
            out.append(("draw_from_deck", {}))
        if second:
            return out
        cnt = {}
        for c in self.hand[p]:
            cnt[face(c)] = cnt.get(face(c), 0) + 1
        for r in ROUTES:
            for f in FACES:
                for k in range(0, 7):
                    if self.claim_ok(p, r, f, k, cnt):
                        out.append(("claim_route", {"route": r["id"], "face": f, "locomotives": k}))
        if self.tdeck:
            out.append(("draw_tickets", {}))
        if not out:
            out.append(("pass", {}))
        return out

    def apply(self, p, act):
        assert act in self.legal(p), act
        name, a = act
        self.actions += 1
        end = True
        if name != "pass":
            self.passes = 0
        if name == "draw_face_up":
            self.take_face(self.market, self.hand[p], a["face"], 1)
            self.refill_market()
            if self.step == "main" and a["face"] != "locomotive" and self.can_second():
                self.step, end = "second_draw", False
        elif name == "draw_from_deck":
            self.draw_one(self.hand[p])
            if self.step == "main" and self.can_second():
                self.step, end = "second_draw", False
        elif name == "claim_route":
            r = ROUTES[RIDX[a["route"]]]
            L, k, f = r["length"], a["locomotives"], a["face"]
            if f != "locomotive":
                self.take_face(self.hand[p], self.discard, f, L - k)
            self.take_face(self.hand[p], self.discard, "locomotive", k)
            self.trains[p] -= L
            self.owner[r["index"]] = p
            self.score[p] += POINTS[L]
            self.refill_market()
        elif name == "draw_tickets":
            m = min(C["tickets_per_draw"], len(self.tdeck))
            for _ in range(m):
                ins(self.pending[p], self.tdeck.pop(0))
            self.step, end = "choose_tickets", False
        elif name == "keep_tickets":
            pend = list(self.pending[p])
            bits = [a["keep_1"], a["keep_2"], a["keep_3"]]
            for i, c in enumerate(pend):
                if bits[i]:
                    ins(self.tickets[p], c)
                else:
                    self.tdeck.append(c)
            self.pending[p] = []
        elif name == "pass":
            self.passes += 1
        if end:
            self.turns += 1
            if self.end_turn == 0 and self.trains[p] <= C["last_round_trains"]:
                self.end_turn = self.turns + self.n
            self.current = p % self.n + 1
            self.step = "choose_tickets" if self.turns < self.n else "main"
        cond = None
        if self.end_turn > 0 and self.turns >= self.end_turn:
            cond = "final_round"
        elif self.passes >= self.n:
            cond = "stalemate"
        elif self.turns >= self.max_turns:
            cond = "turn_limit"
        if cond:
            self.final_scoring(cond)

    def edges(self, p):
        return [r for r in ROUTES if self.owner[r["index"]] == p]

    def connected(self, p, a, b):
        adj = {}
        for r in self.edges(p):
            adj.setdefault(r["a"], set()).add(r["b"])
            adj.setdefault(r["b"], set()).add(r["a"])
        seen, st = {a}, [a]
        while st:
            x = st.pop()
            if x == b:
                return True
            for y in adj.get(x, ()):
                if y not in seen:
                    seen.add(y)
                    st.append(y)
        return False

    def longest(self, p):
        es = self.edges(p)
        inc = {}
        for i, r in enumerate(es):
            inc.setdefault(r["a"], []).append(i)
            inc.setdefault(r["b"], []).append(i)
        best = 0
        used = [False] * len(es)

        def dfs(v, total):
            nonlocal best
            best = max(best, total)
            for i in inc.get(v, ()):
                if not used[i]:
                    used[i] = True
                    r = es[i]
                    dfs(r["b"] if r["a"] == v else r["a"], total + r["length"])
                    used[i] = False

        for v in inc:
            dfs(v, 0)
        return best

    def final_scoring(self, cond):
        n = self.n
        self.completed = {p: 0 for p in range(1, n + 1)}
        self.longest_len = {}
        self.bonus = {p: 0 for p in range(1, n + 1)}
        self.route_score = dict(self.score)
        for p in range(1, n + 1):
            for c in self.tickets[p]:
                t = TICKETS[c - T0]
                if self.connected(p, t["a"], t["b"]):
                    self.score[p] += t["points"]
                    self.completed[p] += 1
                else:
                    self.score[p] -= t["points"]
            self.longest_len[p] = self.longest(p)
        best = max(self.longest_len.values())
        if best > 0:
            for p in range(1, n + 1):
                if self.longest_len[p] == best:
                    self.score[p] += C["longest_path_bonus"]
                    self.bonus[p] = 1
        key = {p: (self.score[p], self.completed[p], self.bonus[p]) for p in range(1, n + 1)}
        ranks = [1 + sum(1 for q in range(1, n + 1) if key[q] > key[p]) for p in range(1, n + 1)]
        self.outcome = {"condition": cond, "key": None, "ranks": ranks}


def faces(zone):
    return [face(c) for c in zone]


def driver_run(n, seed, policy):
    g = Game(n, seed)
    pick = Xoshiro256StarStar.stream(seed, 1)
    counts = []
    while g.outcome is None:
        acts = g.legal(g.current)
        assert acts, "deadlock"
        counts.append(len(acts))
        if policy == "random":
            i = pick.uniform(len(acts))
        elif policy == "first":
            i = 0
        else:
            i = len(acts) - 1
        g.apply(g.current, acts[i])
    return g, counts


def fmt_act(a):
    name, args = a
    if not args:
        return name
    return name + "(" + ", ".join(f"{k}: {str(v).lower() if isinstance(v, bool) else v}" for k, v in args.items()) + ")"


if __name__ == "__main__":
    g = Game(2, 42)
    print("SETUP n=2 seed=42")
    for p in (1, 2):
        print(" hand", p, faces(g.hand[p]), "ids", g.hand[p])
        print(" pending", p, faces(g.pending[p]))
    print(" market", faces(g.market), "resets", g.market_resets)
    print(" deck top 5", faces(g.deck[:5]), "count", len(g.deck))
    print(" ticket deck top 3", faces(g.tdeck[:3]), "count", len(g.tdeck))
    print(" legal seat 1:", [fmt_act(a) for a in g.legal(1)])
    g.apply(1, g.legal(1)[0])
    g.apply(2, g.legal(2)[-1])
    la = g.legal(1)
    print(" first main turn seat 1:", len(la), [fmt_act(a) for a in la[:12]], "...", [fmt_act(a) for a in la[-3:]])
    for n, seed in [(2, 42), (3, 7), (4, 1), (5, 0)]:
        g = Game(n, seed)
        print(f"SETUP n={n} seed={seed}: market {faces(g.market)} resets {g.market_resets} hand1 {faces(g.hand[1])} pending1 {faces(g.pending[1])}")
    for policy in ("random", "first", "last"):
        for n, seed in [(2, 1), (3, 2), (4, 3), (5, 4), (2, 42), (4, 42)]:
            g, counts = driver_run(n, seed, policy)
            claimed = {p: [r["id"] for r in g.edges(p)] for p in range(1, n + 1)}
            print(f"RUN {policy} n={n} seed={seed}: cond={g.outcome['condition']} turns={g.turns} actions={g.actions} "
                  f"scores={[g.score[p] for p in range(1, n+1)]} route_pts={[g.route_score[p] for p in range(1, n+1)]} "
                  f"completed={[g.completed[p] for p in range(1, n+1)]} longest={[g.longest_len[p] for p in range(1, n+1)]} "
                  f"ranks={g.outcome['ranks']} routes={[len(claimed[p]) for p in range(1, n+1)]} trains={[g.trains[p] for p in range(1, n+1)]} "
                  f"reshuffles={g.reshuffles} resets={g.market_resets} maxlegal={max(counts)}")
