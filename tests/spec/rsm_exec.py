# US-207 D-1 D-3 E-1 N-1: an interpreter of the canonical AST (rsm_parser.py)
# that also runs the constructs added by US-207: step guards, `repeat` and
# `otherwise` (section 7.8, 10.3, 10.10), component patterns and positions
# (8.6, 9.1, 9.8), procedures and `do` (7.15, 9.9), tables and cards with
# `faces` (7.4), edge fields and `parallel` (7.5), zones as sets and filters
# (8.5), `connected` and `longest_trail` (8.7), `turn_end` triggers (7.10,
# 10.5). Written by the tester of US-207 from docs/dsl-spec.md only, without
# reading rsm_engine.py beyond its NotImplementedError guard, so that it is a
# second, independent reading of the spec. Grids are not supported.
# It is slow and not the engine (US-106, US-208). Standard library only.

import bisect

from rsm_rng import rules_stream

I64_MIN = -(2**63)
I64_MAX = 2**63 - 1
LIMIT_53 = 2**53 - 1
STEP_BUDGET = 1_000_000


class RuleError(Exception):
    def __init__(self, code, message, from_trigger=False):
        super().__init__("%s %s" % (code, message))
        self.code = code
        self.from_trigger = from_trigger


class Player(int):
    """A seat (section 6.3). A separate class so that it never passes as an int key by accident."""

    def __repr__(self):
        return "Player(%d)" % int(self)


class Comp(int):
    """A component, by id (section 7.4). Ids never reach observations."""

    def __repr__(self):
        return "Comp(%d)" % int(self)


def chk(v):
    if v < I64_MIN or v > I64_MAX:
        raise RuleError("E3003", "integer overflow")
    return v


def floor_div(a, b):
    if b == 0:
        raise RuleError("E3004", "division by zero")
    return chk(a // b)  # Python's // is the floor division of section 8.2


def floor_mod(a, b):
    if b == 0:
        raise RuleError("E3004", "remainder by zero")
    return a % b  # sign of b, as in section 8.2


class Budget:
    def __init__(self):
        self.n = 0

    def step(self):
        self.n += 1
        if self.n > STEP_BUDGET:
            raise RuleError("E3006", "step budget exceeded")


class Unit:
    """Section 10.5: a unit of execution, with its fired triggers and budget."""

    def __init__(self, record):
        self.fired = set()
        self.budget = Budget()
        self.record = record


class Ctx:
    def __init__(self, eng, state, unit, actor=None, locals_=None, triggers=True, const=False):
        self.eng = eng
        self.state = state
        self.unit = unit
        self.actor = actor
        self.locals = dict(locals_ or {})
        self.triggers = triggers
        self.const = const

    def sub(self, **kw):
        c = Ctx(self.eng, self.state, self.unit, self.actor, self.locals, self.triggers, self.const)
        for k, v in kw.items():
            setattr(c, k, v)
        return c


class State:
    def __init__(self):
        self.params = {}
        self.n = 0
        self.zones = {}
        self.counters = {}
        self.current = Player(1)
        self.step = 0
        self.turns = 0
        self.rng = None
        self.outcome = None

    def clone(self):
        s = State()
        s.params = self.params
        s.n = self.n
        s.zones = {k: list(v) for k, v in self.zones.items()}
        s.counters = dict(self.counters)
        s.current, s.step, s.turns = self.current, self.step, self.turns
        s.rng = self.rng.copy()
        s.outcome = self.outcome
        return s


def else_body(st):
    e = st.get("else")
    if e is None:
        return None
    return e["body"] if isinstance(e, dict) else e


class Engine:
    """new_game, legal_actions, apply of section 10 for one validated file."""

    def __init__(self, ast, player_count, overrides=None):
        self.ast = ast
        if any(b["node"] == "grid" for b in ast["board"]):
            raise NotImplementedError("grids are outside this interpreter")
        self.trace = []  # (event, ...) of recorded units: setup and apply
        # params (section 7.2, 10.2 step 1)
        self.param_decl = {p["name"]: p for p in ast["params"]}
        self.params = {}
        for p in ast["params"]:
            self.params[p["name"]] = self._literal(p["default"])
        for k, v in (overrides or {}).items():
            if k not in self.params:
                raise RuleError("E2035", "unknown parameter `%s`" % k)
            t = self.param_decl[k]["type"]
            if t["node"] == "bool_type":
                ok = isinstance(v, bool)
            else:
                ok = not isinstance(v, bool) and self._literal(t["min"]) <= v <= self._literal(t["max"])
            if not ok:
                raise RuleError("E2036", "bad override for `%s`" % k)
            self.params[k] = v
        pl = ast["players"]
        if not pl["min"] <= player_count <= pl["max"]:
            raise RuleError("E2037", "player count %d not allowed" % player_count)
        self.n = player_count
        # symbols: enum, node and edge values
        self.enums = {}
        self.value_type = {}
        self.node_types = {}
        self.edge_types = {}
        self.edges = {}  # edge value -> dict(type, a, b, fields)
        self.tables = {}
        self.kinds = []  # declaration order of token and card kinds
        self.kind_fields = {}
        self.counters = {}
        for c in ast["components"]:
            if c["node"] == "enum":
                self.enums[c["name"]] = list(c["values"])
                for v in c["values"]:
                    self.value_type[v] = ("enum", c["name"])
            elif c["node"] == "table":
                self.tables[c["name"]] = c
            elif c["node"] in ("token", "card"):
                self.kinds.append(c)
                self.kind_fields[c["name"]] = [f["name"] for f in c.get("fields", [])]
            elif c["node"] == "counter":
                self.counters[c["name"]] = c
        self.graph_of_node = {}
        for b in ast["board"]:
            for nt in b["nodes"]:
                self.node_types[nt["name"]] = list(nt["values"])
                for v in nt["values"]:
                    self.value_type[v] = ("node", nt["name"])
                    self.graph_of_node[v] = b["name"]
            for et in b["edges"]:
                self.edge_types[et["name"]] = [x["name"] for x in et["edges"]]
                for x in et["edges"]:
                    self.value_type[x["name"]] = ("edge", et["name"])
        self.zone_decl = {z["name"]: z for z in ast["zones"]}
        self.actions = {a["name"]: a for a in ast["actions"]}
        self.procs = {p["name"]: p for p in ast["procedures"]}
        self.steps = ast["turn"]["steps"]
        # constants (section 6.5, 10.2 step 2), with table caches
        self._table_cache = {}
        self._parallel = {}
        for b in ast["board"]:
            for et in b["edges"]:
                for x in et["edges"]:
                    fields = {}
                    for f, v in zip(et["fields"], x["values"]):
                        val = self.const(v)
                        self._check_type(val, f["type"], "E2014")
                        fields[f["name"]] = val
                    self.edges[x["name"]] = {"type": et["name"], "a": x["a"], "b": x["b"], "fields": fields}
        self.counter_range = {}
        for name, c in self.counters.items():
            lo, hi, d = self.const(c["min"]), self.const(c["max"]), self.const(c["default"])
            if lo > hi or not lo <= d <= hi:
                raise RuleError("E2014", "counter `%s`: empty range or default outside it" % name)
            self.counter_range[name] = (lo, hi, d)
        # components (section 7.4)
        self.comp_kind = []
        self.comp_fields = []
        self.start = []  # (zone instance, ids)
        for k in self.kinds:
            fields = k.get("fields", [])
            if k["node"] == "card" and k.get("faces") is not None:
                faces = []
                for row in k["faces"]:
                    vals = tuple(self.const(v) for v in row["values"])
                    for v, f in zip(vals, fields):
                        self._check_type(v, f["type"], "E2014")
                    faces.append(vals)
            else:
                faces = [()]
                for f in fields:
                    faces = [fc + (v,) for fc in faces for v in self.domain(f["type"])]
            zi = self.zone_instance_const(k["start"])
            ids = []
            for fc in faces:
                binding = {f["name"]: v for f, v in zip(fields, fc)}
                copies = 1 if k["copies"] is None else self.const(k["copies"], binding)
                if copies < 0:
                    raise RuleError("E2034", "negative copies")
                for _ in range(copies):
                    ids.append(len(self.comp_kind))
                    self.comp_kind.append(k["name"])
                    self.comp_fields.append(dict(zip([f["name"] for f in fields], fc)))
            self.start.append((zi, ids))
        if len(self.comp_kind) > 1_048_576:
            raise RuleError("E2033", "too many components")
        # zone instances in instance order (section 6.4)
        self.zone_instances = []
        for z in ast["zones"]:
            if z["per"] is None:
                self.zone_instances.append((z["name"], None))
            else:
                for key in self.domain({"node": "named_type", "name": z["per"]}):
                    self.zone_instances.append((z["name"], key))
        self.counter_instances = []
        for name, c in self.counters.items():
            if c["per"] is None:
                self.counter_instances.append((name, None))
            else:
                for key in self.domain({"node": "named_type", "name": c["per"]}):
                    self.counter_instances.append((name, key))
        # action domains (section 7.9)
        self.action_domain = {}
        for a in ast["actions"]:
            combos = [()]
            for p in a["params"]:
                combos = [c + (v,) for c in combos for v in self.domain(p["type"])]
            if len(combos) > 65_536:
                raise RuleError("E2028", "action `%s` has too many combinations" % a["name"])
            self.action_domain[a["name"]] = combos
        # trigger and condition instances (section 6.4)
        self.trigger_instances = []
        for t in ast["triggers"]:
            keys = [None] if t["per"] is None else self.domain({"node": "named_type", "name": t["per"]})
            for key in keys:
                self.trigger_instances.append((t, key))
        self.condition_instances = []
        for c in ast["end"]:
            keys = [None] if c["per"] is None else self.domain({"node": "named_type", "name": c["per"]})
            for key in keys:
                self.condition_instances.append((c, key))

    # -- constants and types -------------------------------------------------

    def _literal(self, e):
        if e["node"] in ("int", "bool"):
            return e["value"]
        if e["node"] == "unary" and e["op"] == "-":
            return -self._literal(e["operand"])
        raise RuleError("E2013", "param types and defaults are literals")

    def const(self, e, binding=None):
        ctx = Ctx(self, None, Unit(False), locals_=binding or {}, const=True)
        return self.eval(e, ctx)

    def domain(self, t):
        if t["node"] == "bool_type":
            return [False, True]
        if t["node"] == "int_type":
            return list(range(self.const(t["min"]), self.const(t["max"]) + 1))
        name = t["name"]
        if name == "player":
            return [Player(i) for i in range(1, self.n + 1)]
        if name in self.enums:
            return list(self.enums[name])
        if name in self.node_types:
            return list(self.node_types[name])
        if name in self.edge_types:
            return list(self.edge_types[name])
        raise RuleError("E2005", "unknown type `%s`" % name)

    def in_type(self, v, t):
        if t["node"] == "bool_type":
            return isinstance(v, bool)
        if t["node"] == "int_type":
            return isinstance(v, int) and not isinstance(v, (bool, Player, Comp)) \
                and self.const(t["min"]) <= v <= self.const(t["max"])
        if t["name"] == "player":
            return isinstance(v, Player) and 1 <= v <= self.n
        return isinstance(v, str) and v in self.domain(t)

    def _check_type(self, v, t, code):
        if not self.in_type(v, t):
            raise RuleError(code, "value %r outside %s" % (v, t))

    def zone_instance_const(self, ref):
        key = None if ref["key"] is None else self.const(ref["key"])
        return (ref["zone"], key)

    # -- creating a game (section 10.2) --------------------------------------

    def new_game(self, seed):
        s = State()
        s.params = self.params
        s.n = self.n
        for zi in self.zone_instances:
            s.zones[zi] = []
        for zi, ids in self.start:
            if zi not in s.zones:
                raise RuleError("E2023", "invalid start zone")
            # Section 7.6: ascending ids, lowest id at the top (position 0).
            s.zones[zi] = sorted(s.zones[zi] + ids)
        for name, key in self.counter_instances:
            s.counters[(name, key)] = self.counter_range[name][2]
        s.rng = rules_stream(seed)
        s.current = Player(1)
        s.step = 0
        s.turns = 0
        unit = Unit(True)
        ctx = Ctx(self, s, unit, actor=None)
        self.exec_block(self.ast["setup"], ctx)
        s.step = self._first_step(s, unit)
        return s

    # -- legal actions (section 10.3) ----------------------------------------

    def legal_actions(self, s, player):
        if s.outcome is not None or player != s.current:
            return []
        step = self.steps[s.step]
        out = []
        for name in step["choose"]:
            out.extend(self._legal_of(s, name))
        if not out and step["otherwise"] is not None:
            out.extend(self._legal_of(s, step["otherwise"]))
        return out

    def _legal_of(self, s, name):
        a = self.actions[name]
        out = []
        for combo in self.action_domain[name]:
            if self._candidate_legal(s, a, combo):
                out.append((int(s.current), name, combo))
        return out

    def _candidate_legal(self, s, a, combo):
        unit = Unit(False)
        binding = {p["name"]: v for p, v in zip(a["params"], combo)}
        ctx = Ctx(self, s, unit, actor=s.current, locals_=binding)
        for cond in a["require"]:
            if not self.eval(cond, ctx):
                return False
        if a["cost"]:
            copy = s.clone()
            cctx = Ctx(self, copy, unit, actor=s.current, locals_=binding)
            for st in a["cost"]:
                watch = self._emptied_watch(copy)
                try:
                    self.exec_primitive(st, cctx)
                except RuleError as e:
                    # Section 10.3: only E3001 and E3002 of a cost statement
                    # itself make the candidate illegal.
                    if e.code in ("E3001", "E3002"):
                        return False
                    raise
                self.after_primitive(cctx, st, watch)
        return True

    # -- applying an action (section 10.4) -----------------------------------

    def apply(self, s, action, check=True):
        player, name, combo = action
        if s.outcome is not None:
            raise RuleError("E3008", "the game is already over")
        a = self.actions.get(name)
        if a is None or len(combo) != len(a["params"]) or \
                not all(self.in_type(v, p["type"]) for v, p in zip(combo, a["params"])):
            raise RuleError("E3012", "malformed action %r" % (action,))
        if check and (player, name, tuple(combo)) not in self.legal_actions(s, Player(player)):
            raise RuleError("E3007", "action is not legal: %r" % (action,))
        t = s.clone()
        unit = Unit(True)
        binding = {p["name"]: v for p, v in zip(a["params"], combo)}
        actor = Player(player)
        ctx = Ctx(self, t, unit, actor=actor, locals_=binding)
        self.trace.append(("action", action))
        for block in (a["cost"], a["effect"]):
            self.exec_block(block or [], ctx)
        cannot_start = self._advance(t, unit)
        # step 4: end conditions in instance order; actor = performer
        for c, key in self.condition_instances:
            cctx = Ctx(self, t, unit, actor=actor, locals_={} if key is None else {c["per"]: key})
            if self.eval(c["when"], cctx):
                self._finish(t, unit, c, key, cctx)
                break
        # Section 10.10 (fix round of US-207): a turn that cannot start is an
        # error only when the game goes on.
        if cannot_start and t.outcome is None:
            raise RuleError("E3016", "no step of the turn can start")
        return t

    def _holds(self, s, unit, step):
        if step["when"] is None:
            return True
        return bool(self.eval(step["when"], Ctx(self, s, unit, actor=s.current)))

    def _first_step(self, s, unit, strict=True):
        for i, st in enumerate(self.steps):
            if self._holds(s, unit, st):
                return i
        if strict:
            raise RuleError("E3016", "no step of the turn can start")
        return None

    def _advance(self, t, unit):
        # Section 10.10.
        i = t.step
        cands = ([i] if self.steps[i]["repeat"] else []) + list(range(i + 1, len(self.steps)))
        for j in cands:
            if self._holds(t, unit, self.steps[j]):
                t.step = j
                return False
        p = t.current
        t.turns = chk(t.turns + 1)
        ctx = Ctx(self, t, unit, actor=p)
        self.fire(ctx, [(tr, key) for tr, key in self.trigger_instances if tr["on"]["event"] == "turn_end"])
        t.current = Player(int(p) % t.n + 1)
        first = self._first_step(t, unit, strict=False)
        t.step = 0 if first is None else first
        return first is None

    def _finish(self, t, unit, c, key, ctx):
        kind = c["outcome"]["kind"]
        n = t.n
        if kind in ("win", "lose"):
            p = self.eval(c["outcome"]["player"], ctx)
            ranks = [(1 if q == p else 2) if kind == "win" else (2 if q == p else 1) for q in range(1, n + 1)]
        elif kind == "draw":
            ranks = [1] * n
        else:
            sc = self.ast["scoring"]
            if sc["final"]:
                self.exec_block(sc["final"], Ctx(self, t, unit, actor=None, triggers=False))
            vals = {q: tuple(t.counters[(c2, Player(q))] for c2 in sc["rank_by"]) for q in range(1, n + 1)}
            ranks = [1 + sum(1 for r in range(1, n + 1) if vals[r] > vals[q]) for q in range(1, n + 1)]
        t.outcome = {"condition": c["name"], "key": key, "ranks": ranks}

    # -- triggers (section 10.5) ---------------------------------------------

    def fire(self, ctx, instances):
        for tr, key in instances:
            ident = (tr["name"], key)
            if ident in ctx.unit.fired:
                continue
            tctx = ctx.sub(locals={} if key is None else {tr["per"]: key})
            try:
                ok = tr["when"] is None or self.eval(tr["when"], tctx)
                if ok:
                    ctx.unit.fired.add(ident)
                    ctx.unit.budget.step()
                    self.exec_block(tr["effect"], tctx)
            except RuleError as e:
                e.from_trigger = True
                raise

    def after_primitive(self, ctx, st, before):
        if not ctx.triggers or before is None:
            return
        hit = []
        for tr, key in self.trigger_instances:
            if tr["on"]["event"] != "emptied":
                continue
            zi = self._emptied_zone(tr, key)
            if before.get(zi, 0) > 0 and len(ctx.state.zones[zi]) == 0:
                hit.append((tr, key))
        if hit:
            self.fire(ctx, hit)

    def _emptied_zone(self, tr, key):
        ref = tr["on"]["zone"]
        if ref["key"] is None:
            return (ref["zone"], None)
        if tr["per"] is not None and ref["key"] == {"node": "name", "name": tr["per"]}:
            return (ref["zone"], key)
        return (ref["zone"], self.const(ref["key"]))

    def _emptied_watch(self, s):
        out = {}
        for tr, key in self.trigger_instances:
            if tr["on"]["event"] == "emptied":
                zi = self._emptied_zone(tr, key)
                out[zi] = len(s.zones[zi])
        return out

    # -- statements (section 9) ----------------------------------------------

    def exec_block(self, stmts, ctx):
        ctx = ctx.sub()  # `let` is visible to the end of its block
        for st in stmts or []:
            self.exec_stmt(st, ctx)

    def exec_stmt(self, st, ctx):
        k = st["node"]
        if k == "if":
            for br in st["branches"]:
                if self.eval(br["cond"], ctx):
                    self.exec_block(br["body"], ctx)
                    return
            eb = else_body(st)
            if eb is not None:
                self.exec_block(eb, ctx)
            return
        if k == "for":
            items = self.set_values(st["over"], ctx)
            for v in items:
                ctx.unit.budget.step()
                self.exec_block(st["body"], ctx.sub(locals={**ctx.locals, st["var"]: v}))
            return
        if k == "do":
            p = self.procs[st["procedure"]]
            args = [self.eval(a, ctx) for a in st["args"]]
            for v, prm in zip(args, p["params"]):
                if not self.in_type(v, prm["type"]):
                    raise RuleError("E3015", "argument %r outside `%s`" % (v, prm["name"]))
            ctx.unit.budget.step()
            pctx = ctx.sub(actor=None, locals={prm["name"]: v for prm, v in zip(p["params"], args)})
            self.exec_block(p["body"], pctx)
            return
        watch = self._emptied_watch(ctx.state) if ctx.triggers else None
        self.exec_primitive(st, ctx)
        self.after_primitive(ctx, st, watch)

    def exec_primitive(self, st, ctx):
        ctx.unit.budget.step()
        s = ctx.state
        k = st["node"]
        if k == "move":
            n = None if st["amount"] == "all" else self.eval(st["amount"], ctx)
            pat = self.pattern(st["pattern"], ctx) if st["pattern"] is not None else None
            src = self.zone_ref(st["from"], ctx)
            dst = self.zone_ref(st["to"], ctx)
            matching = [c for c in s.zones[src] if pat is None or self.matches(c, pat)]
            if n is None:
                n = len(matching)
            if n < 0:
                raise RuleError("E3010", "negative amount")
            if n > len(matching):
                raise RuleError("E3001", "not enough components to move")
            if ctx.unit.record and st["amount"] == "all" and pat is None:
                self.trace.append(("move_all", src, dst, n))
            for _ in range(n):
                seq = s.zones[src]
                if pat is None:
                    c = seq[0]
                else:
                    c = next(x for x in seq if self.matches(x, pat))
                seq.remove(c)
                self._put(s, dst, c, st["bottom"])
            return
        if k == "move_one":
            c = self.eval(st["component"], ctx)
            if not isinstance(c, Comp):
                raise RuleError("E2046", "not a component")
            dst = self.zone_ref(st["to"], ctx)
            for zi, seq in s.zones.items():
                if c in seq:
                    seq.remove(c)
                    break
            self._put(s, dst, c, st["bottom"])
            return
        if k == "deal":
            src = self.zone_ref(st["from"], ctx)
            players = [Player(i) for i in range(1, s.n + 1)]
            if st["amount"] == "all":
                total = len(s.zones[src])
                for i in range(total):
                    self._single(s, src, (st["to"], players[i % s.n]))
            else:
                n = self.eval(st["amount"], ctx)
                if n < 0:
                    raise RuleError("E3010", "negative amount")
                if n * s.n > len(s.zones[src]):
                    raise RuleError("E3001", "not enough components to deal")
                for _ in range(n):
                    for p in players:
                        self._single(s, src, (st["to"], p))
            return
        if k == "shuffle":
            zi = self.zone_ref(st["zone"], ctx)
            if ctx.unit.record:
                self.trace.append(("shuffle", zi, len(s.zones[zi])))
            if len(s.zones[zi]) > 1:
                s.rng.shuffle(s.zones[zi])
            return
        if k == "let":
            ctx.locals[st["name"]] = self.eval(st["value"], ctx)
            return
        if k == "let_roll":
            a, b = self.eval(st["min"], ctx), self.eval(st["max"], ctx)
            v = s.rng.roll(a, b)
            if v is None:
                raise RuleError("E3009", "roll with an empty or too large range")
            ctx.locals[st["name"]] = v
            return
        if k == "assign":
            name = st["target"]["name"]
            key = None if st["target"]["key"] is None else self.eval(st["target"]["key"], ctx)
            val = self.eval(st["value"], ctx)
            cur = s.counters[(name, key)]
            new = {"=": val, "+=": chk(cur + val) if st["op"] == "+=" else None,
                   "-=": chk(cur - val) if st["op"] == "-=" else None}[st["op"]]
            lo, hi, _ = self.counter_range[name]
            if not lo <= new <= hi:
                raise RuleError("E3002", "counter `%s` = %d outside %d to %d" % (name, new, lo, hi))
            s.counters[(name, key)] = new
            return
        raise RuleError("E9999", "unknown statement %s" % k)

    def _single(self, s, src, dst):
        seq = s.zones[src]
        ordered = self.zone_decl[src[0]]["ordered"]
        c = seq[0] if ordered else seq[0]  # top, or lowest id (kept sorted)
        seq.pop(0)
        self._put(s, dst, c, False)

    def _put(self, s, zi, c, bottom):
        seq = s.zones[zi]
        if self.zone_decl[zi[0]]["ordered"]:
            if bottom:
                seq.append(c)
            else:
                seq.insert(0, c)
        else:
            bisect.insort(seq, c)

    def zone_ref(self, ref, ctx):
        name = ref["zone"]
        z = self.zone_decl[name]
        key = None if ref["key"] is None else self.eval(ref["key"], ctx)
        if (z["per"] is None) != (key is None):
            raise RuleError("E2009", "wrong key for zone `%s`" % name)
        return (name, key)

    def as_zone(self, e, ctx):
        if e["node"] == "name" and e["name"] in self.zone_decl:
            return self.zone_ref({"zone": e["name"], "key": None}, ctx)
        if e["node"] == "call" and e["callee"] in self.zone_decl:
            return self.zone_ref({"zone": e["callee"], "key": e["args"][0] if e["args"] else None}, ctx)
        return None

    def pattern(self, p, ctx):
        kind = p["name"] if p["node"] == "name" else p["callee"]
        if kind not in self.kind_fields:
            raise RuleError("E2040", "not a component kind")
        vals = None
        if p["node"] == "call":
            vals = tuple(self.eval(a, ctx) for a in p["args"])
        return (kind, vals)

    def matches(self, c, pat):
        kind, vals = pat
        if self.comp_kind[c] != kind:
            return False
        if vals is None:
            return True
        f = self.comp_fields[c]
        return tuple(f[n] for n in self.kind_fields[kind]) == vals

    # -- expressions (section 8) ---------------------------------------------

    def set_values(self, e, ctx):
        k = e["node"]
        if k == "range":
            a, b = self.eval(e["min"], ctx), self.eval(e["max"], ctx)
            return list(range(a, b + 1))
        if k == "name":
            n = e["name"]
            if n == "players":
                return [Player(i) for i in range(1, ctx.eng.n + 1)]
            if n in self.enums:
                return list(self.enums[n])
            if n in self.node_types:
                return list(self.node_types[n])
            if n in self.edge_types:
                return list(self.edge_types[n])
        if k == "call" and e["callee"] == "neighbors":
            x = self.eval(e["args"][0], ctx)
            others = set()
            for ed in self.edges.values():
                if ed["a"] == x:
                    others.add(ed["b"])
                if ed["b"] == x:
                    others.add(ed["a"])
            t = self.value_type[x][1]
            return [v for v in self.node_types[t] if v in others]
        if k == "call" and e["callee"] == "parallel":
            x = self.eval(e["args"][0], ctx)
            if x not in self._parallel:
                ed = self.edges[x]
                ends = {ed["a"], ed["b"]}
                self._parallel[x] = [o for o in self.edge_types[ed["type"]]
                                     if o != x and {self.edges[o]["a"], self.edges[o]["b"]} == ends]
            return list(self._parallel[x])
        zi = self.as_zone(e, ctx)
        if zi is not None:
            return [Comp(c) for c in ctx.state.zones[zi]]
        raise RuleError("E2008", "not a set: %r" % (e,))

    def eval(self, e, ctx):
        k = e["node"]
        if k in ("int", "bool"):
            return e["value"]
        if k == "paren":
            return self.eval(e["expr"], ctx)
        if k == "name":
            return self.name(e["name"], ctx)
        if k == "unary":
            v = self.eval(e["operand"], ctx)
            return (not v) if e["op"] == "not" else chk(-v)
        if k == "binary":
            op = e["op"]
            if op == "and":
                return bool(self.eval(e["left"], ctx)) and bool(self.eval(e["right"], ctx))
            if op == "or":
                return bool(self.eval(e["left"], ctx)) or bool(self.eval(e["right"], ctx))
            a = self.eval(e["left"], ctx)
            b = self.eval(e["right"], ctx)
            if op == "+":
                return chk(a + b)
            if op == "-":
                return chk(a - b)
            if op == "*":
                return chk(a * b)
            if op == "/":
                return floor_div(a, b)
            if op == "mod":
                return floor_mod(a, b)
            return {"==": a == b, "!=": a != b, "<": a < b, "<=": a <= b, ">": a > b, ">=": a >= b}[op]
        if k == "in_range":
            v = self.eval(e["value"], ctx)
            return self.eval(e["min"], ctx) <= v <= self.eval(e["max"], ctx)
        if k == "attr":
            return self.attr(self.eval(e["object"], ctx), e["attr"])
        if k == "call":
            return self.call(e, ctx)
        if k == "comprehension":
            return self.comprehension(e, ctx)
        raise RuleError("E9999", "unknown expression %s" % k)

    def name(self, n, ctx):
        if n in ctx.locals:
            return ctx.locals[n]
        if n in self.params:
            return self.params[n]
        if n in self.value_type:
            return n
        if n == "actor":
            if ctx.actor is None:
                raise RuleError("E3011", "`actor` is undefined here")
            return ctx.actor
        if ctx.const:
            raise RuleError("E2013", "`%s` is not a constant" % n)
        if n == "turns":
            return ctx.state.turns
        if n in self.counters:
            return ctx.state.counters[(n, None)]
        raise RuleError("E2002", "unknown name `%s`" % n)

    def attr(self, v, f):
        if isinstance(v, Comp):
            return self.comp_fields[v][f]
        if isinstance(v, str) and v in self.edges:
            ed = self.edges[v]
            return ed[f] if f in ("a", "b") else ed["fields"][f]
        raise RuleError("E2010", "no field `%s` on %r" % (f, v))

    def call(self, e, ctx):
        f, args = e["callee"], e["args"]
        if f == "count":
            if len(args) == 2:
                zi = self.as_zone(args[0], ctx)
                pat = self.pattern(args[1], ctx)
                return sum(1 for c in ctx.state.zones[zi] if self.matches(c, pat))
            zi = self.as_zone(args[0], ctx) if not ctx.const else None
            if zi is not None:
                return len(ctx.state.zones[zi])
            if args[0] == {"node": "name", "name": "players"}:
                return self.n
            return len(self.set_values(args[0], ctx))
        if f in self.tables:
            t = self.tables[f]
            vals = tuple(self.eval(a, ctx) for a in args)
            for v, prm in zip(vals, t["params"]):
                if not self.in_type(v, prm["type"]):
                    raise RuleError("E3015", "table `%s`: %r outside `%s`" % (f, v, prm["name"]))
            ck = (f, vals)
            if ck not in self._table_cache:
                for row in t["rows"]:
                    keys = tuple(self.const(x) for x in row["keys"])
                    if keys == vals:
                        val = self.const(row["value"])
                        if not self.in_type(val, t["type"]):
                            raise RuleError("E2014", "table `%s` value out of range" % f)
                        self._table_cache[ck] = val
                        break
                else:
                    raise RuleError("E2042", "table `%s` has no row %r" % (f, vals))
            return self._table_cache[ck]
        if f in ("min", "max"):
            a, b = self.eval(args[0], ctx), self.eval(args[1], ctx)
            return min(a, b) if f == "min" else max(a, b)
        if ctx.const:
            raise RuleError("E2013", "`%s(...)` is not a constant" % f)
        if f in self.counters:
            key = self.eval(args[0], ctx)
            return ctx.state.counters[(f, key)]
        if f == "top":
            zi = self.as_zone(args[0], ctx)
            seq = ctx.state.zones[zi]
            if not seq:
                raise RuleError("E3005", "`top` of an empty zone")
            return Comp(seq[0])
        if f == "at":
            zi = self.as_zone(args[0], ctx)
            i = self.eval(args[1], ctx)
            seq = ctx.state.zones[zi]
            if not 1 <= i <= len(seq):
                raise RuleError("E3014", "position %d outside the zone" % i)
            return Comp(seq[i - 1])
        if f == "next":
            p = self.eval(args[0], ctx)
            return Player(int(p) % self.n + 1)
        if f == "seat":
            return int(self.eval(args[0], ctx))
        if f == "adjacent":
            x, y = self.eval(args[0], ctx), self.eval(args[1], ctx)
            return any({ed["a"], ed["b"]} == {x, y} for ed in self.edges.values())
        raise RuleError("E2002", "unknown function `%s`" % f)

    def comprehension(self, e, ctx):
        f = e["callee"]
        pre = [self.eval(a, ctx) for a in e["args"]]
        items = self.set_values(e["over"], ctx)
        var = e["var"]
        budget = ctx.unit.budget

        def passing():
            for v in items:
                budget.step()
                c = ctx.sub(locals={**ctx.locals, var: v})
                if e["filter"] is None or self.eval(e["filter"], c):
                    yield v, c

        if f == "all":
            return all(bool(self.eval(e["body"], c)) for _, c in passing())
        if f == "any":
            return any(bool(self.eval(e["body"], c)) for _, c in passing())
        if f == "sum":
            total = 0
            for _, c in passing():
                total = chk(total + self.eval(e["body"], c))
            return total
        if f == "count":
            return sum(1 for _ in passing())
        if f == "connected":
            sub = [v for v, _ in passing()]
            budget.step()
            return connected(self.edges, pre[0], pre[1], sub)
        if f == "longest_trail":
            weighted = []
            for v, c in passing():
                w = self.eval(e["body"], c)
                if w < 0:
                    raise RuleError("E3017", "negative weight in `longest_trail`")
                weighted.append((self.edges[v]["a"], self.edges[v]["b"], w))
            budget.step()
            return longest_trail(weighted)
        raise RuleError("E2002", "unknown function `%s`" % f)

    # -- helpers for tests ---------------------------------------------------

    def face(self, c):
        return (self.comp_kind[c], dict(self.comp_fields[c]))

    def check_invariants(self, s):
        bad = []
        for inv in self.ast["invariants"]:
            if not self.eval(inv["expr"], Ctx(self, s, Unit(False), actor=None)):
                bad.append(inv["name"])
        return bad

    def evaluate(self, s, expr, locals_=None):
        return self.eval(expr, Ctx(self, s, Unit(False), actor=None, locals_=locals_))


def connected(edges, x, y, sub):
    """Section 8.7: a path in the subgraph from x to y, or x == y."""
    reach, todo = {x}, [x]
    while todo:
        v = todo.pop()
        for name in sub:
            a, b = edges[name]["a"], edges[name]["b"]
            for u, w in ((a, b), (b, a)):
                if u == v and w not in reach:
                    reach.add(w)
                    todo.append(w)
    return y in reach


def longest_trail(weighted):
    """Section 8.7: the heaviest trail; depth-first search from every node,
    marking used edges (the algorithm the spec suggests)."""
    inc = {}
    for i, (a, b, w) in enumerate(weighted):
        inc.setdefault(a, []).append((i, b, w))
        inc.setdefault(b, []).append((i, a, w))
    best = 0
    used = [False] * len(weighted)

    def dfs(v, total):
        nonlocal best
        if total > best:
            best = total
        for i, u, w in inc.get(v, []):
            if not used[i]:
                used[i] = True
                dfs(u, total + w)
                used[i] = False

    for v in inc:
        dfs(v, 0)
    return best


def action_text(action):
    """Section 12.1 canonical text, without the seat."""
    _, name, combo = action
    return name, combo
