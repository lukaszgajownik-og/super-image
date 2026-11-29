# US-101 D-2 N-1: War (games/war/war.rsm) simulated by a hand-coded
# interpreter of that one game, written from docs/dsl-spec.md only
# (sections 7.4, 7.6, 7.8, 9.1, 9.2, 9.3, 10.2 - 10.6, 11). It does not use
# the DSL parser, so it cross-checks both the spec vectors and the generic
# mini engine (rsm_engine.py).

from rsm_rng import rules_stream

RANKS = list(range(2, 15))
SUITS = ["clubs", "diamonds", "hearts", "spades"]


def face(card_id):
    # Section 7.4: ids by field combination, first field (rank) slowest.
    return RANKS[card_id // len(SUITS)], SUITS[card_id % len(SUITS)]


def setup(seed):
    rng = rules_stream(seed)
    # 7.6: the start zone holds ids ascending, lowest id at position 0.
    box = list(range(len(RANKS) * len(SUITS)))
    # 9.3 / 11.4: shuffle box.
    rng.shuffle(box)
    # 9.2: deal all from box to pile -> single moves to seats 1, 2, 1, 2...
    # 9.1: take from the top (position 0) of the ordered box, put on top
    # (position 0) of the ordered pile.
    piles = {1: [], 2: []}
    seat = 1
    while box:
        card = box.pop(0)
        piles[seat].insert(0, card)
        seat = 2 if seat == 1 else 1
    return rng, piles


def play(seed, max_turns=2000):
    """Return (turns, condition, key, ranks, piles_after_setup)."""
    _, piles = setup(seed)
    after_setup = {p: list(v) for p, v in piles.items()}
    battle = {1: [], 2: []}
    current = 1
    turns = 0
    players = [1, 2]

    def nxt(p):
        return p % 2 + 1  # 8.5: seat(p) mod n + 1

    while True:
        actor = current
        # effect of `battle`:
        for p in players:  # move 1 from pile(p) to battle(p)
            if not piles[p]:
                raise RuntimeError("E3001 at turn %d" % turns)
            battle[p].insert(0, piles[p].pop(0))
        mine = face(battle[actor][0])[0]
        theirs = face(battle[nxt(actor)][0])[0]
        if mine > theirs:
            target = lambda p: actor  # noqa: E731
        elif theirs > mine:
            target = lambda p: nxt(actor)  # noqa: E731
        else:
            target = lambda p: p  # noqa: E731
        for p in players:  # move all from battle(p) to bottom of pile(...)
            dest = target(p)
            n = len(battle[p])
            for _ in range(n):
                piles[dest].append(battle[p].pop(0))
        # 10.4 step 3: advance the turn (one step only).
        turns += 1
        current = nxt(current)
        # invariant cards_in_piles
        assert sum(len(piles[p]) for p in players) == 52
        # 10.4 step 4: end conditions in instance order.
        for p in players:  # out_of_cards per player
            if len(piles[p]) == 0:
                ranks = [1 if q != p else 2 for q in players]
                return turns, "out_of_cards", p, ranks, after_setup
        if turns >= max_turns:  # turn_limit
            return turns, "turn_limit", None, [1, 1], after_setup
