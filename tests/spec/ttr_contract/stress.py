import sys
from collections import Counter
ARGS = list(sys.argv); sys.argv = [sys.argv[0], sys.argv[1]]
import importlib.util, os
spec = importlib.util.spec_from_file_location("ttr", os.path.join(os.path.dirname(os.path.abspath(__file__)), "ttr_contract.py"))
ttr = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ttr)
from rsm_rng import Xoshiro256StarStar

res = Counter()
mx = Counter()
for seed in range(int(ARGS[2]) if len(ARGS) > 2 else 3):
    for n in (2, 3, 4, 5):
        g = ttr.Game(n, seed)
        pick = Xoshiro256StarStar.stream(seed, 9)
        while g.outcome is None:
            acts = g.legal(g.current)
            assert acts
            # hoarding policy: never claim unless forced, prefer tickets keep-all
            pref = [a for a in acts if a[0] in ("draw_tickets",)]
            keep_all = [a for a in acts if a[0] == "keep_tickets" and all(a[1].values()) ]
            nonclaim = [a for a in acts if a[0] != "claim_route"]
            if keep_all:
                a = keep_all[-1]
            elif seed % 2 == 0 and pref:
                a = pref[0]
            elif nonclaim and pick.uniform(10) < 9:
                a = nonclaim[pick.uniform(len(nonclaim))]
            else:
                a = acts[pick.uniform(len(acts))]
            g.apply(g.current, a)
            mx["pass"] += a[0] == "pass"
        res[(n, g.outcome["condition"])] += 1; print(seed, n, g.outcome["condition"], g.turns, flush=True)
        mx["maxturns"] = max(mx["maxturns"], g.turns)
print(sorted(res.items()), dict(mx))
