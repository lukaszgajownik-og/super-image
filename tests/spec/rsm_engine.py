# US-101 D-2 D-3 D-4 N-1: a small, slow interpreter of the canonical AST
# (rsm_parser.py) for the subset of DSL v0 that Nim and War use, written from
# docs/dsl-spec.md sections 6.4, 7, 8, 9, 10, 11 and 12. It exists to check
# that the spec is executable and that its examples and vectors agree; it is
# not the engine (US-106). Triggers, boards and `final` are not supported
# and raise NotImplementedError, and so do the extensions of US-207.
# Standard library only.

import copy

from rsm_rng import rules_stream

I64_MIN = -(2**63)
I64_MAX = 2**63 - 1
STEP_BUDGET = 1_000_000


class RuleError(Exception):
    def __init__(self, code, message):
        super().__init__("%s %s" % (code, message))
        self.code = code


def checked(v):
    if v < I64_MIN or v > I64_MAX:
        raise RuleError("E3003", "integer overflow")
    return v


def floor_div(a, b):
    # Section 8.2 pseudocode, with truncating `/` and `%` as in Rust.
    if b == 0:
        raise RuleError("E3004", "division by zero")
    if a == I64_MIN and b == -1:
        raise RuleError("E3003", "integer overflow")
    q = _trunc_div(a, b)
    r = a - b * q
    if r != 0 and (r < 0) != (b < 0):
        q = q - 1
    return q


def floor_mod(a, b):
    if b == 0:
        raise RuleError("E3004", "remainder by zero")
    if b == -1:
        return 0
    r = a - b * _trunc_div(a, b)
    if r != 0 and (r < 0) != (b < 0):
        r = r + b
    return r


def _trunc_div(a, b):
    q = abs(a) // abs(b)
    return q if (a < 0) == (b < 0) else -q


class Player(int):
    """A seat. Distinct from int so that type confusion shows."""


class Rules:
    def __init__(self, ast):
        self.ast = ast
        if ast["triggers"] or ast["board"] or (ast["scoring"] and ast["scoring"]["final"]):
            raise NotImplementedError("triggers, boards and final are outside this mini engine")
        # US-207: the extensions are specified, not run here (US-208 runs them).
        if ast["procedures"] or any(c["node"] == "table" or c.get("faces") is not None for c in ast["components"]):
            raise NotImplementedError("procedures, tables and faces are outside this mini engine")
        if any(s["when"] is not None or s["repeat"] or s["otherwise"] is not None for s in ast["turn"]["steps"]):
            raise NotImplementedError("step guards and `otherwise` are outside this mini engine")
        found = []

        def walk(x):
            if isinstance(x, dict):
                if x.get("node") in ("move_one", "do") or (x.get("node") == "move" and x.get("pattern")) \
                        or (x.get("node") == "comprehension" and (x.get("args") or x.get("filter"))):
                    found.append(x["node"])
                for v in x.values():
                    walk(v)
            elif isinstance(x, list):
                for v in x:
                    walk(v)

        walk(ast)
        if found:
            raise NotImplementedError("%s are outside this mini engine" % sorted(set(found)))
        self.params = {p["name"]: p for p in ast["params"]}
        self.enums = {}
        self.kinds = []
        self.counters = {c["name"]: c for c in ast["components"] if c["node"] == "counter"}
        for c in ast["components"]:
            if c["node"] == "enum":
                self.enums[c["name"]] = c["values"]
            elif c["node"] in ("token", "card"):
                self.kinds.append(c)
        self.enum_of = {v: e for e, vs in self.enums.items() for v in vs}
        self.zones = {z["name"]: z for z in ast["zones"]}
        self.actions = {a["name"]: a for a in ast["actions"]}
        self.steps = ast["turn"]["steps"]


class State:
    def __init__(self):
        self.params = {}
        self.n = 0
        self.zones = {}  # (name, key) -> list of ids
        self.counters = {}  # (name, key) -> int
        self.current = 1
        self.step = 0
        self.turns = 0
        self.rng = None
        self.outcome = None

    def clone(self):
        s = State()
        s.params = dict(self.params)
        s.n = self.n
        s.zones = {k: list(v) for k, v in self.zones.items()}
        s.counters = dict(self.counters)
        s.current, s.step, s.turns = self.current, self.step, self.turns
        s.rng = self.rng.copy()
        s.outcome = copy.deepcopy(self.outcome)
        return s


class Ctx:
    def __init__(self, rules, state, actor=None):
        self.rules = rules
        self.state = state
        self.actor = actor
        self.locals = {}
        self.steps = 0

    def step(self):
        self.steps += 1
        if self.steps > STEP_BUDGET:
            raise RuleError("E3006", "step budget exceeded")


class Engine:
    def __init__(self, ast):
        self.rules = Rules(ast)

    # -- domains (section 6.4) ------------------------------------------------
    def domain(self, ctx, typ):
        if typ["node"] == "bool_type":
            return [False, True]
        if typ["node"] == "int_type":
            lo = self.eval(ctx, typ["min"])
            hi = self.eval(ctx, typ["max"])
            return list(range(lo, hi + 1))
        name = typ["name"]
        return self.set_of(ctx, {"node": "name", "name": name})

    def key_domain(self, ctx, per):
        if per is None:
            return [None]
        if per == "player":
            return [Player(p) for p in range(1, ctx.state.n + 1)]
        if per in self.rules.enums:
            return list(self.rules.enums[per])
        raise NotImplementedError("per %s" % per)

    def set_of(self, ctx, node):
        if node["node"] == "name":
            name = node["name"]
            if name == "players":
                return [Player(p) for p in range(1, ctx.state.n + 1)]
            if name in self.rules.enums:
                return list(self.rules.enums[name])
            raise RuleError("E2008", "not a set: %s" % name)
        if node["node"] == "range":
            lo = self.eval(ctx, node["min"])
            hi = self.eval(ctx, node["max"])
            return list(range(lo, hi + 1))
        raise RuleError("E2008", "not a set")

    # -- game creation (section 10.2) -------------------------------------------
    def new_game(self, player_count=None, seed=0, overrides=None):
        r = self.rules
        ast = r.ast
        lo, hi = ast["players"]["min"], ast["players"]["max"]
        if player_count is None:
            player_count = lo
        if not lo <= player_count <= hi:
            raise RuleError("E2037", "player count not allowed")
        s = State()
        s.n = player_count
        overrides = overrides or {}
        for name in overrides:
            if name not in r.params:
                raise RuleError("E2035", "unknown parameter")
        ctx = Ctx(r, s)
        for p in ast["params"]:
            s.params[p["name"]] = self.eval(ctx, p["default"])
        for name, value in overrides.items():
            typ = r.params[name]["type"]
            if typ["node"] == "int_type":
                if isinstance(value, bool) or not isinstance(value, int) or value not in self.domain(ctx, typ):
                    raise RuleError("E2036", "bad override")
            elif not isinstance(value, bool):
                raise RuleError("E2036", "bad override")
            s.params[name] = value
        # zones: every instance, in instance order
        for z in ast["zones"]:
            for k in self.key_domain(ctx, z["per"]):
                s.zones[(z["name"], k)] = []
        # component ids (section 7.4)
        self.faces = []
        next_id = 0
        for kind in r.kinds:
            copies = 1 if kind["copies"] is None else self.eval(ctx, kind["copies"])
            if copies < 0:
                raise RuleError("E2034", "negative copies")
            combos = [{}]
            for f in kind.get("fields", []):
                combos = [dict(c, **{f["name"]: v}) for c in combos for v in self.domain(ctx, f["type"])]
            start = self.zone_inst(ctx, kind["start"])
            for combo in combos:
                for _ in range(copies):
                    self.faces.append((kind["name"], combo))
                    s.zones[start].append(next_id)
                    next_id += 1
        for c in ast["components"]:
            if c["node"] == "counter":
                for k in self.key_domain(ctx, c["per"]):
                    s.counters[(c["name"], k)] = self.eval(ctx, c["default"])
        s.rng = rules_stream(seed)
        s.current, s.step, s.turns, s.outcome = 1, 0, 0, None
        self.run_block(Ctx(r, s), ast["setup"])
        return s

    # -- zones --------------------------------------------------------------------
    def zone_inst(self, ctx, ref):
        z = self.rules.zones.get(ref["zone"])
        if z is None:
            raise RuleError("E2003", "unknown zone %s" % ref["zone"])
        if (z["per"] is None) != (ref["key"] is None):
            raise RuleError("E2009", "wrong key")
        key = None if ref["key"] is None else self.eval(ctx, ref["key"])
        if z["per"] == "player":
            key = Player(key)
        return (ref["zone"], key)

    def take_one(self, s, src):
        seq = s.zones[src]
        if not seq:
            raise RuleError("E3001", "not enough components")
        return seq.pop(0)  # ordered: top; unordered: lowest id (kept sorted)

    def put_one(self, s, dst, cid, bottom):
        seq = s.zones[dst]
        if self.rules.zones[dst[0]]["ordered"]:
            if bottom:
                seq.append(cid)
            else:
                seq.insert(0, cid)
        else:
            if bottom:
                raise RuleError("E2016", "bottom of an unordered zone")
            seq.append(cid)
            seq.sort()

    # -- statements (section 9) ---------------------------------------------------
    def run_block(self, ctx, stmts):
        if not stmts:
            return
        saved = dict(ctx.locals)
        for st in stmts:
            self.run(ctx, st)
        ctx.locals = saved

    def run(self, ctx, st):
        s = ctx.state
        kind = st["node"]
        if kind in ("move", "deal", "shuffle", "let", "let_roll", "assign"):
            ctx.step()
        if kind == "move":
            if st["amount"] == "all":
                src = self.zone_inst(ctx, st["from"])
                dst = self.zone_inst(ctx, st["to"])
                n = len(s.zones[src])
            else:
                n = self.eval(ctx, st["amount"])
                src = self.zone_inst(ctx, st["from"])
                dst = self.zone_inst(ctx, st["to"])
            if n < 0:
                raise RuleError("E3010", "negative amount")
            if n > len(s.zones[src]):
                raise RuleError("E3001", "not enough components")
            if st["bottom"] and not self.rules.zones[dst[0]]["ordered"]:
                raise RuleError("E2016", "bottom of an unordered zone")
            for _ in range(n):
                self.put_one(s, dst, self.take_one(s, src), st["bottom"])
        elif kind == "deal":
            src = self.zone_inst(ctx, st["from"])
            target = st["to"]
            if self.rules.zones[target]["per"] != "player":
                raise RuleError("E2022", "deal target is not per player")
            if st["amount"] == "all":
                p = 1
                while s.zones[src]:
                    self.put_one(s, (target, Player(p)), self.take_one(s, src), False)
                    p = p % s.n + 1
            else:
                n = self.eval(ctx, st["amount"])
                if n < 0:
                    raise RuleError("E3010", "negative amount")
                for _ in range(n):
                    for p in range(1, s.n + 1):
                        self.put_one(s, (target, Player(p)), self.take_one(s, src), False)
        elif kind == "shuffle":
            z = self.zone_inst(ctx, st["zone"])
            if not self.rules.zones[z[0]]["ordered"]:
                raise RuleError("E2016", "shuffle of an unordered zone")
            s.rng.shuffle(s.zones[z])
        elif kind == "let":
            ctx.locals[st["name"]] = self.eval(ctx, st["value"])
        elif kind == "let_roll":
            a = self.eval(ctx, st["min"])
            b = self.eval(ctx, st["max"])
            v = s.rng.roll(a, b)
            if v is None:
                raise RuleError("E3009", "bad roll range")
            ctx.locals[st["name"]] = v
        elif kind == "assign":
            name = st["target"]["name"]
            c = self.rules.counters.get(name)
            if c is None:
                raise RuleError("E2020", "not a counter")
            key = None if st["target"]["key"] is None else self.eval(ctx, st["target"]["key"])
            value = self.eval(ctx, st["value"])
            old = s.counters[(name, key)]
            new = {"=": value, "+=": checked(old + value), "-=": checked(old - value)}[st["op"]]
            if not self.eval(ctx, c["min"]) <= new <= self.eval(ctx, c["max"]):
                raise RuleError("E3002", "counter out of range")
            s.counters[(name, key)] = new
        elif kind == "if":
            for br in st["branches"]:
                if self.eval(ctx, br["cond"]):
                    self.run_block(ctx, br["body"])
                    return
            if st["else"]:
                self.run_block(ctx, st["else"]["body"])
        elif kind == "for":
            for v in self.set_of(ctx, st["over"]):
                ctx.step()
                saved = dict(ctx.locals)
                ctx.locals[st["var"]] = v
                self.run_block(ctx, st["body"])
                ctx.locals = saved
        else:
            raise NotImplementedError(kind)

    # -- expressions (section 8) --------------------------------------------------
    def eval(self, ctx, e):
        k = e["node"]
        if k == "int":
            return e["value"]
        if k == "bool":
            return e["value"]
        if k == "paren":
            return self.eval(ctx, e["expr"])
        if k == "name":
            n = e["name"]
            if n in ctx.locals:
                return ctx.locals[n]
            if n in ctx.state.params:
                return ctx.state.params[n]
            if n == "actor":
                if ctx.actor is None:
                    raise RuleError("E2012", "actor is not available here")
                return ctx.actor
            if n == "turns":
                return ctx.state.turns
            if n in self.rules.enum_of:
                return n
            if n in self.rules.counters:
                return ctx.state.counters[(n, None)]
            raise RuleError("E2002", "unknown name %s" % n)
        if k == "unary":
            v = self.eval(ctx, e["operand"])
            if e["op"] == "not":
                return not v
            return checked(-v)
        if k == "binary":
            op = e["op"]
            if op == "and":
                return bool(self.eval(ctx, e["left"])) and bool(self.eval(ctx, e["right"]))
            if op == "or":
                return bool(self.eval(ctx, e["left"])) or bool(self.eval(ctx, e["right"]))
            a = self.eval(ctx, e["left"])
            b = self.eval(ctx, e["right"])
            if op == "+":
                return checked(a + b)
            if op == "-":
                return checked(a - b)
            if op == "*":
                return checked(a * b)
            if op == "/":
                return floor_div(a, b)
            if op == "mod":
                return floor_mod(a, b)
            return {"==": a == b, "!=": a != b, "<": a < b, "<=": a <= b, ">": a > b, ">=": a >= b}[op]
        if k == "in_range":
            v = self.eval(ctx, e["value"])
            return self.eval(ctx, e["min"]) <= v <= self.eval(ctx, e["max"])
        if k == "attr":
            obj = self.eval(ctx, e["object"])
            kind, fields = self.faces[obj[1]] if isinstance(obj, tuple) else (None, None)
            if fields is None or e["attr"] not in fields:
                raise RuleError("E2010", "unknown field")
            return fields[e["attr"]]
        if k == "comprehension":
            out = [] if e["callee"] == "sum" else None
            total = 0
            for v in self.set_of(ctx, e["over"]):
                ctx.step()
                saved = dict(ctx.locals)
                ctx.locals[e["var"]] = v
                val = self.eval(ctx, e["body"])
                ctx.locals = saved
                if e["callee"] == "all" and not val:
                    return False
                if e["callee"] == "any" and val:
                    return True
                if e["callee"] == "sum":
                    total = checked(total + val)
            del out
            return {"all": True, "any": False, "sum": total}[e["callee"]]
        if k == "call":
            return self.call(ctx, e)
        raise NotImplementedError(k)

    def call(self, ctx, e):
        f = e["callee"]
        args = e["args"]
        s = ctx.state
        if f == "count":
            a = args[0]
            if a["node"] == "name" and (a["name"] == "players" or a["name"] in self.rules.enums):
                return len(self.set_of(ctx, a))
            if a["node"] == "range":
                return len(self.set_of(ctx, a))
            return len(s.zones[self.zone_arg(ctx, a)])
        if f == "top":
            z = self.zone_arg(ctx, args[0])
            if not self.rules.zones[z[0]]["ordered"]:
                raise RuleError("E2016", "top of an unordered zone")
            if not s.zones[z]:
                raise RuleError("E3005", "top of an empty zone")
            return ("component", s.zones[z][0])
        if f == "next":
            p = self.eval(ctx, args[0])
            return Player(p % s.n + 1)
        if f == "seat":
            return int(self.eval(ctx, args[0]))
        if f == "min":
            return min(self.eval(ctx, args[0]), self.eval(ctx, args[1]))
        if f == "max":
            return max(self.eval(ctx, args[0]), self.eval(ctx, args[1]))
        if f in self.rules.counters:
            key = self.eval(ctx, args[0]) if args else None
            return s.counters[(f, key)]
        raise RuleError("E2002", "unknown function %s" % f)

    def zone_arg(self, ctx, a):
        if a["node"] == "name":
            return self.zone_inst(ctx, {"zone": a["name"], "key": None})
        if a["node"] == "call" and len(a["args"]) == 1:
            return self.zone_inst(ctx, {"zone": a["callee"], "key": a["args"][0]})
        raise RuleError("E2009", "not a zone")

    # -- legal actions, apply (sections 10.3, 10.4) ----------------------------------
    def legal_actions(self, s, player):
        if s.outcome is not None or player != s.current:
            return []
        out = []
        step = self.rules.steps[s.step]
        for name in step["choose"]:
            a = self.rules.actions[name]
            ctx = Ctx(self.rules, s, Player(player))
            combos = [[]]
            for p in a["params"]:
                combos = [c + [(p["name"], v)] for c in combos for v in self.domain(ctx, p["type"])]
            for combo in combos:
                c2 = Ctx(self.rules, s, Player(player))
                c2.locals = dict(combo)
                if not all(self.eval(c2, cond) for cond in a["require"]):
                    continue
                if a["cost"]:
                    trial = s.clone()
                    c3 = Ctx(self.rules, trial, Player(player))
                    c3.locals = dict(combo)
                    try:
                        self.run_block(c3, a["cost"])
                    except RuleError as ex:
                        if ex.code in ("E3001", "E3002"):
                            continue
                        raise
                out.append({"player": player, "action": name, "args": dict(combo)})
        return out

    def apply(self, s, action):
        if s.outcome is not None:
            raise RuleError("E3008", "game over")
        if action not in self.legal_actions(s, action["player"]):
            raise RuleError("E3007", "not legal")
        n = s.clone()
        a = self.rules.actions[action["action"]]
        ctx = Ctx(self.rules, n, Player(action["player"]))
        ctx.locals = dict(action["args"])
        self.run_block(ctx, a["cost"])
        self.run_block(ctx, a["effect"])
        if n.step == len(self.rules.steps) - 1:
            n.turns += 1
            n.current = n.current % n.n + 1
            n.step = 0
        else:
            n.step += 1
        for cond in self.rules.ast["end"]:
            for key in self.key_domain(ctx, cond["per"]):
                c2 = Ctx(self.rules, n, Player(action["player"]))
                if cond["per"] is not None:
                    c2.locals[cond["per"]] = key
                if self.eval(c2, cond["when"]):
                    n.outcome = self.outcome(c2, cond, key)
                    return n
        return n

    def outcome(self, ctx, cond, key):
        o = cond["outcome"]
        n = ctx.state.n
        if o["kind"] == "draw":
            ranks = [1] * n
        elif o["kind"] in ("win", "lose"):
            p = self.eval(ctx, o["player"])
            if o["kind"] == "win":
                ranks = [1 if q == p else 2 for q in range(1, n + 1)]
            else:
                ranks = [2 if q == p else 1 for q in range(1, n + 1)]
        else:
            raise NotImplementedError("by_score")
        return {"condition": cond["name"], "key": int(key) if isinstance(key, Player) else key, "ranks": ranks}

    def check_invariants(self, s):
        bad = []
        for inv in self.rules.ast["invariants"]:
            if not self.eval(Ctx(self.rules, s), inv["expr"]):
                bad.append(inv["name"])
        return bad

    # -- data shapes (section 12) ---------------------------------------------------
    def face(self, cid):
        kind, fields = self.faces[cid]
        return {"kind": kind, "fields": dict(fields)}

    def observation(self, s, player):
        zones = []
        for (name, key), ids in s.zones.items():
            z = self.rules.zones[name]
            shown = z["visibility"] == "public" or (z["visibility"] == "owner" and key == player)
            zones.append({
                "zone": name,
                "key": int(key) if isinstance(key, Player) else key,
                "count": len(ids),
                "components": [self.face(i) for i in ids] if shown else None,
            })
        counters = [
            {"counter": name, "key": int(k) if isinstance(k, Player) else k, "value": v}
            for (name, k), v in s.counters.items()
        ]
        return {
            "player": player,
            "player_count": s.n,
            "current_player": s.current,
            "step": self.rules.steps[s.step]["name"],
            "turns": s.turns,
            "params": dict(s.params),
            "zones": zones,
            "counters": counters,
            "outcome": s.outcome,
        }


def action_text(action):
    """Section 12.1 canonical text form."""
    args = action["args"]
    if not args:
        return action["action"]
    return "%s(%s)" % (action["action"], ", ".join("%s: %s" % (k, _val(v)) for k, v in args.items()))


def _val(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    return str(v)
