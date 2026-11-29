# US-207 D-1 N-1: Ticket to Ride as fixed by part 3 of
# docs/games/ticket-to-ride.md (the contract), hand-coded by the tester of
# US-207 from that text and from docs/dsl-spec.md sections 11 and 12, with
# the data of docs/games/ticket-to-ride.data.json. It does not read the DSL
# and does not use tests/spec/ttr_contract/, so it is a third, independent
# reading: check_us207.py compares it with the sketch of section 17.2 run on
# the same data by rsm_exec.py. Private test data (US-206): never publish.
# Standard library only.

import bisect
import json
import os

from rsm_rng import Xoshiro256StarStar, rules_stream

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DATA_PATH = os.path.join(ROOT, "docs", "games", "ticket-to-ride.data.json")


def load_data():
    with open(DATA_PATH, encoding="utf-8") as f:
        return json.load(f)


class Data:
    def __init__(self, d=None):
        d = d or load_data()
        self.raw = d
        self.colors = list(d["colors"])  # 8 colors in canonical order
        # Section 3.1, decision 7: the `face` parameter has 10 values.
        self.face_domain = self.colors + ["locomotive", "gray"]
        self.routes = sorted(d["routes"], key=lambda r: r["index"])
        self.route_by_id = {r["id"]: r for r in self.routes}
        self.tickets = sorted(d["tickets"], key=lambda t: t["index"])
        self.points = {int(k): v for k, v in d["route_points"].items()}
        c = d["constants"]
        self.per_color = c["cards_per_color"]
        self.locos = c["locomotives"]
        self.trains = c["trains_per_player"]
        self.n_cards = self.per_color * len(self.colors) + self.locos

    def face(self, card):
        # Section 3.2: 12c + k for colors, 96 + k for locomotives.
        return self.colors[card // self.per_color] if card < self.per_color * len(self.colors) else "locomotive"

    def ticket(self, tid):
        return self.tickets[tid - self.n_cards]


class Game:
    def __init__(self, data, n, seed, max_turns=1000):
        self.d = data
        self.n = n
        self.max_turns = max_turns
        self.rng = rules_stream(seed)
        self.shuffles = 0  # reshuffles of the discards (section 3.4, draw_one step 1)
        self.resets = 0  # market replacements (refill_market step 2)
        # Section 3.3 / 3.5 step 1.
        self.deck = list(range(data.n_cards))
        self.market, self.discard = [], []
        self.hand = {p: [] for p in self.players()}
        self.tdeck = list(range(data.n_cards, data.n_cards + len(data.tickets)))
        self.pending = {p: [] for p in self.players()}
        self.tickets = {p: [] for p in self.players()}
        self.score = {p: 0 for p in self.players()}
        self.trains_left = {p: data.trains for p in self.players()}
        self.claimed_by = {r["id"]: 0 for r in data.routes}
        self.end_turn = 0
        self.passes = 0
        self.tickets_completed = {p: 0 for p in self.players()}
        self.longest_path = {p: 0 for p in self.players()}
        self.longest_bonus = {p: 0 for p in self.players()}
        self.outcome = None
        # 3.5 steps 2 - 7.
        self.rng.shuffle(self.deck)
        self.rng.shuffle(self.tdeck)
        for _ in range(4):
            for p in self.players():
                bisect.insort(self.hand[p], self.deck.pop(0))
        self.refill_market()
        for _ in range(3):
            for p in self.players():
                bisect.insort(self.pending[p], self.tdeck.pop(0))
        self.current = 1
        self.step = "choose_tickets"
        self.turns = 0

    def players(self):
        return range(1, self.n + 1)

    # -- section 3.4 ---------------------------------------------------------

    def draw_one(self, dest):
        if not self.deck and self.discard:
            self.deck = sorted(self.discard)
            self.discard = []
            self.rng.shuffle(self.deck)
            self.shuffles += 1
        if self.deck:
            bisect.insort(dest, self.deck.pop(0))

    def fill_market(self):
        while len(self.market) < 5 and (self.deck or self.discard):
            self.draw_one(self.market)

    def locos_in(self, zone):
        return sum(1 for c in zone if self.d.face(c) == "locomotive")

    def refill_market(self):
        self.fill_market()
        resets = 0
        while self.locos_in(self.market) >= 3 and resets < 3:
            self.discard = sorted(self.discard + self.market)
            self.market = []
            resets += 1
            self.resets += 1
            self.fill_market()

    def can_draw_second(self):
        return bool(self.deck or self.discard or any(self.d.face(c) != "locomotive" for c in self.market))

    def has(self, p, face, k):
        return sum(1 for c in self.hand[p] if self.d.face(c) == face) >= k

    def take(self, zone, face, dest):
        c = next(c for c in zone if self.d.face(c) == face)  # lowest id
        zone.remove(c)
        bisect.insort(dest, c)

    # -- section 3.7 ---------------------------------------------------------

    def legal(self):
        if self.outcome is not None:
            return []
        p = self.current
        out = []
        if self.step == "choose_tickets":
            m = len(self.pending[p])
            min_keep = 2 if self.turns < self.n else 1
            for k1 in (False, True):
                for k2 in (False, True):
                    for k3 in (False, True):
                        keep = (k1, k2, k3)
                        if any(keep[i] for i in range(m, 3)):
                            continue
                        if sum(keep) >= min_keep:
                            out.append(("keep_tickets", keep))
            return out
        market_faces = {self.d.face(c) for c in self.market}
        for f in self.d.face_domain:
            if f in market_faces and (self.step == "main" or f != "locomotive"):
                out.append(("draw_face_up", (f,)))
        if self.deck or self.discard:
            out.append(("draw_from_deck", ()))
        if self.step == "second_draw":
            return out
        for r in self.d.routes:
            if self.claimed_by[r["id"]] != 0:
                continue
            t = r["twin"]
            if t is not None:
                if self.n <= 3 and self.claimed_by[t] != 0:
                    continue
                if self.n >= 4 and self.claimed_by[t] == p:
                    continue
            L = r["length"]
            if self.trains_left[p] < L:
                continue
            for f in self.d.face_domain:
                for k in range(0, 7):
                    if k > L:
                        continue
                    if f == "locomotive":
                        if k != L:
                            continue
                    else:
                        if not (k < L and (r["color"] == "gray" or r["color"] == f) and self.has(p, f, L - k)):
                            continue
                    if not self.has(p, "locomotive", k):
                        continue
                    out.append(("claim_route", (r["id"], f, k)))
        if self.tdeck:
            out.append(("draw_tickets", ()))
        if not out:
            out.append(("pass", ()))
        return out

    def apply(self, action):
        name, args = action
        assert action in self.legal(), action
        p = self.current
        nxt = None  # None: end of the turn
        if name == "draw_face_up":
            (f,) = args
            self.take(self.market, f, self.hand[p])
            self.refill_market()
            self.passes = 0
            if self.step == "main" and f != "locomotive" and self.can_draw_second():
                nxt = "second_draw"
        elif name == "draw_from_deck":
            self.draw_one(self.hand[p])
            self.passes = 0
            if self.step == "main" and self.can_draw_second():
                nxt = "second_draw"
        elif name == "claim_route":
            rid, f, k = args
            L = self.d.route_by_id[rid]["length"]
            if f != "locomotive":
                for _ in range(L - k):
                    self.take(self.hand[p], f, self.discard)
            for _ in range(k):
                self.take(self.hand[p], "locomotive", self.discard)
            self.trains_left[p] -= L
            self.claimed_by[rid] = p
            self.score[p] += self.d.points[L]
            self.refill_market()
            self.passes = 0
        elif name == "draw_tickets":
            for _ in range(min(3, len(self.tdeck))):
                bisect.insort(self.pending[p], self.tdeck.pop(0))
            self.passes = 0
            nxt = "choose_tickets"
        elif name == "keep_tickets":
            pend = self.pending[p]
            kept = [pend[i] for i in range(3) if args[i]]
            back = [c for c in pend if c not in kept]
            for c in kept:
                bisect.insort(self.tickets[p], c)
            for c in back:  # ascending ids, each under the deck
                self.tdeck.append(c)
            self.pending[p] = []
            self.passes = 0
        elif name == "pass":
            self.passes += 1
        if nxt is not None:
            self.step = nxt
        else:
            # Section 3.6, end of the turn.
            self.turns += 1
            if self.end_turn == 0 and self.trains_left[p] <= 2:
                self.end_turn = self.turns + self.n
            self.current = p % self.n + 1
            self.step = "choose_tickets" if self.turns < self.n else "main"
        # Section 3.8.
        for cond, holds in (("final_round", self.end_turn > 0 and self.turns >= self.end_turn),
                            ("stalemate", self.passes >= self.n),
                            ("turn_limit", self.turns >= self.max_turns)):
            if holds:
                self.final_scoring(cond)
                break

    # -- section 3.9 ---------------------------------------------------------

    def network(self, p):
        return [(r["a"], r["b"], r["length"]) for r in self.d.routes if self.claimed_by[r["id"]] == p]

    def final_scoring(self, cond):
        self.route_points = dict(self.score)
        for p in self.players():
            net = self.network(p)
            for tid in self.tickets[p]:
                t = self.d.ticket(tid)
                if reachable(net, t["a"], t["b"]):
                    self.score[p] += t["points"]
                    self.tickets_completed[p] += 1
                else:
                    self.score[p] -= t["points"]
        for p in self.players():
            self.longest_path[p] = trail(self.network(p))
        best = max(self.longest_path.values())
        if best > 0:
            for p in self.players():
                if self.longest_path[p] == best:
                    self.score[p] += 10
                    self.longest_bonus[p] = 1
        key = {p: (self.score[p], self.tickets_completed[p], self.longest_bonus[p]) for p in self.players()}
        ranks = [1 + sum(1 for q in self.players() if key[q] > key[p]) for p in self.players()]
        self.outcome = {"condition": cond, "key": None, "ranks": ranks}

    def snapshot(self):
        """Section 3.12 point 1."""
        return {
            "current": self.current, "step": self.step, "turns": self.turns,
            "score": [self.score[p] for p in self.players()],
            "trains_left": [self.trains_left[p] for p in self.players()],
            "hand": [len(self.hand[p]) for p in self.players()],
            "tickets": [len(self.tickets[p]) for p in self.players()],
            "claimed": sorted((r, o) for r, o in self.claimed_by.items() if o),
            "deck": len(self.deck), "discard": len(self.discard), "market": len(self.market),
            "market_faces": [self.d.face(c) for c in self.market],
        }


def reachable(net, x, y):
    reach, todo = {x}, [x]
    while todo:
        v = todo.pop()
        for a, b, _ in net:
            for u, w in ((a, b), (b, a)):
                if u == v and w not in reach:
                    reach.add(w)
                    todo.append(w)
    return y in reach


def trail(net):
    """Longest trail, written differently from rsm_exec.longest_trail: an
    explicit stack over (node, used edge set, weight)."""
    best = 0
    nodes = {a for a, _, _ in net} | {b for _, b, _ in net}
    for start in nodes:
        stack = [(start, frozenset(), 0)]
        while stack:
            v, used, w = stack.pop()
            best = max(best, w)
            for i, (a, b, ln) in enumerate(net):
                if i in used:
                    continue
                if a == v:
                    stack.append((b, used | {i}, w + ln))
                elif b == v:
                    stack.append((a, used | {i}, w + ln))
    return best


def driver(kind, seed):
    """Part 5.2: random (stream 1, one uniform per decision), first, last."""
    bot = Xoshiro256StarStar.stream(seed, 1)

    def pick(n):
        if kind == "random":
            return bot.uniform(n)
        return 0 if kind == "first" else n - 1
    return pick
