# US-101 D-6: a partial static validator, written from docs/dsl-spec.md
# sections 6.1, 6.2, 7, 9.1, 14.1 and 14.2. It implements only the checks
# that section 17.1 claims for the two examples, so that those claims are
# tested instead of asserted. It is not US-104.
#
# US-207 D-1 D-6 D-11: also the checks that section 17.3 claims for the
# sketch of section 17.2 and the new rows of section 14.1 (patterns,
# procedures, tables, rows, edge fields, `move x to z`, step guards,
# `otherwise`). Still partial: no type checker.

from rsm_lexer import PREDECLARED

REQUIRED_SECTIONS = ["game", "players", "turn", "actions", "end"]

# Section 9.8: the calls whose result is a component of a known zone.
COMPONENT_SOURCES = ("top", "at")


def global_names(ast):
    """Section 6.1, in declaration order: (name, what)."""
    out = []
    g = ast["game"]
    if g:
        out.append((g["name"], "game"))
    for p in ast["params"]:
        out.append((p["name"], "param"))
    for c in ast["components"]:
        out.append((c["name"], c["node"]))
        if c["node"] == "enum":
            out.extend((v, "enum value") for v in c["values"])
    for b in ast["board"]:
        out.append((b["name"], b["node"]))
        if b["node"] == "graph":
            for n in b["nodes"]:
                out.append((n["name"], "node type"))
                out.extend((v, "node") for v in n["values"])
            for e in b["edges"]:
                out.append((e["name"], "edge type"))
                out.extend((x["name"], "edge") for x in e["edges"])
        else:
            out.append((b["cell"], "cell type"))
    for z in ast["zones"]:
        out.append((z["name"], "zone"))
    if ast["turn"]:
        for s in ast["turn"]["steps"]:
            out.append((s["name"], "step"))
    for key, what in (("actions", "action"), ("procedures", "procedure"), ("triggers", "trigger"),
                      ("end", "condition"), ("invariants", "invariant"), ("goals", "goal")):
        for d in ast[key]:
            out.append((d["name"], what))
    return out


def walk_statements(stmts, f):
    for st in stmts or []:
        f(st)
        if st["node"] == "if":
            for br in st["branches"]:
                walk_statements(br["body"], f)
            walk_statements((st["else"] or {}).get("body"), f)
        elif st["node"] == "for":
            walk_statements(st["body"], f)


def all_statement_blocks(ast):
    yield "setup", ast["setup"]
    for a in ast["actions"]:
        yield "action " + a["name"], a["cost"]
        yield "action " + a["name"], a["effect"]
    for p in ast["procedures"]:
        yield "procedure " + p["name"], p["body"]
    for t in ast["triggers"]:
        yield "trigger " + t["name"], t["effect"]
    if ast["scoring"]:
        yield "scoring", ast["scoring"]["final"]


def walk_expr(e, f):
    if isinstance(e, dict):
        if "node" in e:
            f(e)
        for v in e.values():
            if isinstance(v, (dict, list)):
                walk_expr(v, f)
    elif isinstance(e, list):
        for v in e:
            walk_expr(v, f)


def pattern_kind(p):
    """Kind named by a pattern (section 8.6): a `name` or `call` node."""
    if p is None:
        return None
    return p["name"] if p["node"] == "name" else p.get("callee")


def zone_of_call(e):
    """`z` or `z(k)` as a zone name, or None."""
    if e["node"] == "name":
        return e["name"]
    if e["node"] == "call" and len(e["args"]) <= 1:
        return e["callee"]
    return None


def component_origins(stmts, zones, bound=None):
    """Section 9.8: for every `move x to B`, the zone `x` comes from, or None
    when it is unknown (E2046). Locals bound by `let` to `top`/`at`, and
    `for` variables over a zone, are followed."""
    bound = dict(bound or {})
    out = []

    def origin(e):
        if e["node"] == "call" and e["callee"] in COMPONENT_SOURCES and e["args"]:
            z = zone_of_call(e["args"][0])
            return z if z in zones else None
        if e["node"] == "name":
            return bound.get(e["name"])
        return None

    for st in stmts or []:
        k = st["node"]
        if k == "let":
            z = origin(st["value"])
            if z is not None:
                bound[st["name"]] = z
        elif k == "move_one":
            out.append((st, origin(st["component"])))
        elif k == "if":
            for br in st["branches"]:
                out.extend(component_origins(br["body"], zones, bound))
            out.extend(component_origins((st["else"] or {}).get("body") or [], zones, bound))
        elif k == "for":
            inner = dict(bound)
            inner.pop(st["var"], None)
            z = zone_of_call(st["over"]) if st["over"]["node"] in ("name", "call") else None
            if z in zones:
                inner[st["var"]] = z
            out.extend(component_origins(st["body"], zones, inner))
    return out


def zone_kinds(ast):
    """Section 14.2: smallest sets closed under start and move/deal."""
    kinds = {z["name"]: set() for z in ast["zones"]}
    for c in ast["components"]:
        if c["node"] in ("token", "card") and c["start"]["zone"] in kinds:
            kinds[c["start"]["zone"]].add(c["name"])
    edges = []  # (from, to, only this kind or None)
    for _, stmts in all_statement_blocks(ast):
        def f(st):
            if st["node"] == "move":
                edges.append((st["from"]["zone"], st["to"]["zone"], pattern_kind(st.get("pattern"))))
            elif st["node"] == "deal":
                edges.append((st["from"]["zone"], st["to"], None))
        walk_statements(stmts, f)
        for st, src in component_origins(stmts, kinds):
            if src is not None:
                edges.append((src, st["to"]["zone"], None))
    changed = True
    while changed:
        changed = False
        for a, b, only in edges:
            if a in kinds and b in kinds:
                add = kinds[a] if only is None else kinds[a] & {only}
                if not add <= kinds[b]:
                    kinds[b] |= add
                    changed = True
    return kinds


# -- constants for table domains (section 6.5, with default params) ---------

class NotConstant(Exception):
    pass


def const_value(ast, e):
    params = {p["name"]: p["default"] for p in ast["params"]}
    k = e["node"]
    if k in ("int", "bool"):
        return e["value"]
    if k == "paren":
        return const_value(ast, e["expr"])
    if k == "unary" and e["op"] == "-":
        return -const_value(ast, e["operand"])
    if k == "name" and e["name"] in params:
        return const_value(ast, params[e["name"]])
    if k == "binary" and e["op"] in ("+", "-", "*"):
        a, b = const_value(ast, e["left"]), const_value(ast, e["right"])
        return {"+": a + b, "-": a - b, "*": a * b}[e["op"]]
    if k == "call" and e["callee"] == "count" and e["args"] == [{"node": "name", "name": "players"}]:
        return ast["players"]["min"] if ast["players"] else 1
    raise NotConstant()


def finite_values(ast, typ):
    """Canonical order of a finite type (section 6.4), or None if unknown."""
    if typ["node"] == "bool_type":
        return [False, True]
    if typ["node"] == "int_type":
        try:
            return list(range(const_value(ast, typ["min"]), const_value(ast, typ["max"]) + 1))
        except NotConstant:
            return None
    name = typ["name"]
    for c in ast["components"]:
        if c["node"] == "enum" and c["name"] == name:
            return list(c["values"])
    for b in ast["board"]:
        if b["node"] == "graph":
            for n in b["nodes"]:
                if n["name"] == name:
                    return list(n["values"])
            for t in b["edges"]:
                if t["name"] == name:
                    return [x["name"] for x in t["edges"]]
    return None


def key_value(e):
    if e["node"] in ("int", "bool"):
        return e["value"]
    if e["node"] == "unary":
        return -e["operand"]["value"]
    return e["name"]


def table_checks(ast, out):
    tables = [c for c in ast["components"] if c["node"] == "table"]
    for t in tables:
        domains = [finite_values(ast, p["type"]) for p in t["params"]]
        for p in t["params"]:
            if p["type"]["node"] == "named_type" and p["type"]["name"] == "player":
                out.append(("E2008", "table `%s`: a parameter of type `player` has no literal keys" % t["name"]))
            if p["type"]["node"] == "int_type":
                for bound in (p["type"]["min"], p["type"]["max"]):
                    lit = bound if bound["node"] != "unary" else bound["operand"]
                    if lit["node"] != "int":
                        out.append(("E2013", "table `%s`: the range of `%s` must be literal" % (t["name"], p["name"])))
        for r in t["rows"]:
            if len(r["keys"]) != len(t["params"]):
                out.append(("E2043", "table `%s`: a row has %d keys, the table has %d parameters"
                            % (t["name"], len(r["keys"]), len(t["params"]))))
        if any(d is None for d in domains):
            continue
        combos = [[]]
        for d in domains:
            combos = [c + [v] for c in combos for v in d]
        rows = [[key_value(k) for k in r["keys"]] for r in t["rows"] if len(r["keys"]) == len(t["params"])]
        if rows != combos:
            first = next((c for c, r in zip(combos, rows) if c != r), None)
            out.append(("E2042", "table `%s` does not list its keys once in canonical order (first difference: %s)"
                        % (t["name"], first if first is not None else "row count")))


def calls_in(stmts, names):
    out = []

    def f(st):
        if st["node"] == "do":
            out.append(st["procedure"])
    walk_statements(stmts, f)
    return [n for n in out if n in names]


def value_types(ast):
    """Global value names -> their type: enum values, nodes, edges."""
    out = {}
    for c in ast["components"]:
        if c["node"] == "enum":
            for v in c["values"]:
                out[v] = c["name"]
    for b in ast["board"]:
        if b["node"] == "graph":
            for n in b["nodes"]:
                for v in n["values"]:
                    out[v] = n["name"]
            for t in b["edges"]:
                for x in t["edges"]:
                    out[x["name"]] = t["name"]
    return out


INT_CALLS = ("count", "sum", "seat", "min", "max", "longest_trail")
BOOL_CALLS = ("all", "any", "connected", "adjacent")


def expr_type(e, values):
    """A shallow type of an expression (section 6.3), or None if unknown.
    Enough for the checks below; it is not the type checker of US-104."""
    k = e["node"]
    if k == "int":
        return "int"
    if k == "bool":
        return "bool"
    if k == "paren":
        return expr_type(e["expr"], values)
    if k == "unary":
        return "bool" if e["op"] == "not" else "int"
    if k == "binary":
        if e["op"] in ("+", "-", "*", "/", "mod"):
            return "int"
        return "bool"
    if k == "in_range":
        return "bool"
    if k == "name":
        if e["name"] == "turns":
            return "int"
        return values.get(e["name"])
    if k in ("call", "comprehension"):
        if e["callee"] in INT_CALLS:
            return "int"
        if e["callee"] in BOOL_CALLS:
            return "bool"
    return None


def field_type_name(typ):
    if typ["node"] == "int_type":
        return "int"
    if typ["node"] == "bool_type":
        return "bool"
    return typ["name"]


def type_checks(ast, out):
    """US-207 fix round: the E2008, E2009, E2010, E2021, E2038 and E2041
    cases of section 14.1 that a shallow type is enough for."""
    values = value_types(ast)
    edge_types = {t["name"]: t for b in ast["board"] if b["node"] == "graph" for t in b["edges"]}
    kinds = {c["name"]: c for c in ast["components"] if c["node"] in ("token", "card")}
    tables = {c["name"]: c for c in ast["components"] if c["node"] == "table"}
    # Step guards are bool (14.1 Turn).
    for st in (ast["turn"] or {"steps": []})["steps"]:
        if st.get("when") is not None and expr_type(st["when"], values) not in (None, "bool"):
            out.append(("E2008", "the guard of step `%s` is not `bool`" % st["name"]))
    # Pattern values and `faces` values have the field types (8.6, 7.4).
    def check_values(where, fields, args):
        for f, a in zip(fields, args):
            want, got = field_type_name(f["type"]), expr_type(a, values)
            if got is not None and got != want:
                out.append(("E2008", "%s: `%s` is `%s`, found `%s`" % (where, f["name"], want, got)))

    def pattern_values(e):
        if e["node"] == "call" and e["callee"] == "count" and len(e["args"]) == 2:
            pat = e["args"][1]
            if pat["node"] == "call" and pat["callee"] in kinds:
                check_values("pattern `%s`" % pat["callee"], kinds[pat["callee"]].get("fields") or [], pat["args"])
        if e["node"] == "move" and e.get("pattern") and e["pattern"]["node"] == "call" \
                and e["pattern"]["callee"] in kinds:
            pat = e["pattern"]
            check_values("pattern `%s`" % pat["callee"], kinds[pat["callee"]].get("fields") or [], pat["args"])
        if e["node"] == "comprehension" and e["callee"] in ("connected", "longest_trail"):
            over = e["over"]
            ok = (over["node"] == "name" and over["name"] in edge_types) or \
                 (over["node"] == "call" and over["callee"] == "parallel")
            if not ok:
                out.append(("E2008", "`%s` needs a set of edges of one edge type" % e["callee"]))
    walk_expr(ast, pattern_values)
    for c in kinds.values():
        for r in c.get("faces") or []:
            check_values("a face of `%s`" % c["name"], c["fields"], r["values"])
    # Events (7.10): `emptied` needs a zone, `turn_end` takes none.
    for t in ast["triggers"]:
        ev = t["on"]
        if ev["event"] == "emptied" and ev["zone"] is None:
            out.append(("E2038", "`emptied` needs a zone instance in trigger `%s`" % t["name"]))
        if ev["event"] == "turn_end" and ev["zone"] is not None:
            out.append(("E2009", "`turn_end` takes no argument in trigger `%s`" % t["name"]))
    # `final` takes no move of any form (7.12).
    if ast["scoring"]:
        def in_final(st):
            if st["node"] in ("move", "move_one", "deal", "shuffle", "let_roll"):
                out.append(("E2021", "`%s` is not allowed in `final`" % st["node"]))
        walk_statements(ast["scoring"]["final"], in_final)
    # Tables do not reach themselves (E2041, 6.5).
    graph = {}
    for name, t in tables.items():
        used = set()

        def calls(e, used=used):
            if e["node"] == "call" and e["callee"] in tables:
                used.add(e["callee"])
        walk_expr([r["value"] for r in t["rows"]], calls)
        graph[name] = used

    def reaches(a, b, seen=()):
        return any(n == b or (n not in seen and reaches(n, b, seen + (n,))) for n in graph.get(a, ()))

    for name in tables:
        if reaches(name, name):
            out.append(("E2041", "table `%s` reaches itself through its rows" % name))
    # Edge fields (E2010): parameters and comprehension variables of an edge type.
    def edge_fields(tname):
        return {"a", "b"} | {f["name"] for f in edge_types[tname].get("fields", [])}

    def attr_checks(scope, edge_vars):
        def f(e):
            if e["node"] == "attr" and e["object"]["node"] == "name" and e["object"]["name"] in edge_vars:
                tname = edge_vars[e["object"]["name"]]
                if e["attr"] not in edge_fields(tname):
                    out.append(("E2010", "edge type `%s` has no field `%s`" % (tname, e["attr"])))
        walk_expr(scope, f)

    for key in ("actions", "procedures"):
        for a in ast[key]:
            ev = {p["name"]: p["type"]["name"] for p in a["params"]
                  if p["type"]["node"] == "named_type" and p["type"]["name"] in edge_types}
            if ev:
                attr_checks(a, ev)

    def comp_vars(e):
        if e["node"] == "comprehension" and e["over"]["node"] == "name" and e["over"]["name"] in edge_types:
            attr_checks([e["body"], e["filter"]] if e["filter"] else [e["body"]], {e["var"]: e["over"]["name"]})
    walk_expr(ast, comp_vars)


def procedure_checks(ast, out):
    procs = {p["name"]: p for p in ast["procedures"]}
    graph = {n: calls_in(p["body"], procs) for n, p in procs.items()}
    # E2041: no cycle in the call graph.
    state = {}

    def visit(n, path):
        if state.get(n) == "done":
            return
        if state.get(n) == "active":
            out.append(("E2041", "procedure `%s` reaches itself through %s" % (n, " -> ".join(path + [n]))))
            return
        state[n] = "active"
        for m in graph[n]:
            visit(m, path + [n])
        state[n] = "done"

    for n in procs:
        visit(n, [])
    # Transitive statement kinds of a procedure (for E2021 in final).
    def kinds_of(n, seen=()):
        found = set()
        if n in seen:
            return found
        def f(st):
            found.add(st["node"])
        walk_statements(procs[n]["body"], f)
        for m in graph[n]:
            found |= kinds_of(m, seen + (n,))
        return found

    for _, stmts in all_statement_blocks(ast):
        def f(st):
            if st["node"] == "do":
                p = procs.get(st["procedure"])
                if p is None:
                    out.append(("E2002", "unknown procedure `%s`" % st["procedure"]))
                elif len(st["args"]) != len(p["params"]):
                    out.append(("E2009", "`do %s` takes %d arguments" % (p["name"], len(p["params"]))))
        walk_statements(stmts, f)
    for a in ast["actions"]:
        def in_cost(st):
            if st["node"] == "do":
                out.append(("E2021", "`do` is not allowed in `cost`"))
        walk_statements(a["cost"], in_cost)
    if ast["scoring"]:
        def in_final(st):
            if st["node"] == "do" and st["procedure"] in procs:
                bad = kinds_of(st["procedure"]) & {"move", "move_one", "deal", "shuffle", "let_roll"}
                if bad:
                    out.append(("E2021", "`final` calls `%s`, which uses %s" % (st["procedure"], sorted(bad))))
        walk_statements(ast["scoring"]["final"], in_final)


def validate(ast, assume_ids=()):
    """Return a list of (code, message)."""
    out = []
    present = {
        "game": ast["game"] is not None, "players": ast["players"] is not None,
        "turn": ast["turn"] is not None, "actions": bool(ast["actions"]), "end": bool(ast["end"]),
    }
    for s in REQUIRED_SECTIONS:
        if not present[s]:
            out.append(("E2001", "missing required section `%s`" % s))
    if not ast["end"]:
        out.append(("E2019", "no end condition"))
    # E2006
    seen = {}
    for name, what in global_names(ast):
        if name in PREDECLARED:
            out.append(("E2006", "%s `%s` is a predeclared name" % (what, name)))
        elif name in seen:
            out.append(("E2006", "duplicate name `%s`: %s and %s" % (name, seen[name], what)))
        else:
            seen[name] = what
    globals_ = set(seen) | set(PREDECLARED)
    # E2007: locals (section 6.2): action and procedure parameters, let, for,
    # comprehension variables and `per` keys of conditions and triggers.
    for key, what in (("actions", "action"), ("procedures", "procedure")):
        for a in ast[key]:
            for p in a["params"]:
                if p["name"] in globals_:
                    out.append(("E2007", "parameter `%s` of %s `%s` hides another name" % (p["name"], what, a["name"])))
    for _, stmts in all_statement_blocks(ast):
        def f(st):
            if st["node"] in ("let", "let_roll") and st["name"] in globals_:
                out.append(("E2007", "local `%s` hides another name" % st["name"]))
            if st["node"] == "for" and st["var"] in globals_:
                out.append(("E2007", "loop variable `%s` hides another name" % st["var"]))
        walk_statements(stmts, f)

    def comp(e):
        if e["node"] == "comprehension" and e["var"] in globals_:
            out.append(("E2007", "comprehension variable `%s` hides another name" % e["var"]))

    walk_expr(ast, comp)
    # The `per` key of a condition or trigger binds the name K itself: the
    # one exception to no-shadowing in section 6.2, so it is not E2007. In the
    # body K is a value; K as a set is E2008.
    for key in ("end", "triggers"):
        for d in ast[key]:
            if d["per"] is None:
                continue
            if d["per"] not in globals_:
                out.append(("E2005", "unknown type `%s` in `per`" % d["per"]))

            def as_set(e, k=d["per"]):
                if e["node"] == "comprehension" and e["over"].get("node") == "name" and e["over"]["name"] == k:
                    out.append(("E2008", "`%s` is the key value here, not a set (section 6.2)" % k))

            def loop(st, k=d["per"]):
                if st["node"] == "for" and st["over"].get("node") == "name" and st["over"]["name"] == k:
                    out.append(("E2008", "`%s` is the key value here, not a set (section 6.2)" % k))

            walk_expr(d, as_set)
            walk_statements(d.get("effect"), loop)
    # zones
    zones = {z["name"]: z for z in ast["zones"]}
    for z in ast["zones"]:
        if z["visibility"] not in ("public", "owner", "hidden"):
            out.append(("E2008", "bad visibility"))
        if z["visibility"] == "owner" and z["per"] != "player":
            out.append(("E2011", "`owner` visibility without `per player`"))
    kinds = zone_kinds(ast)
    sources = set()
    for c in ast["components"]:
        if c["node"] in ("token", "card"):
            sources.add(c["start"]["zone"])
            z = zones.get(c["start"]["zone"])
            if z is None:
                out.append(("E2003", "unknown zone `%s`" % c["start"]["zone"]))
            elif z["per"] == "player":
                out.append(("E2023", "invalid start zone"))
    cards = {c["name"] for c in ast["components"] if c["node"] == "card"}
    kind_fields = {c["name"]: (c.get("fields") or []) for c in ast["components"] if c["node"] in ("token", "card")}

    def check_pattern(p):
        k = pattern_kind(p)
        if k not in kind_fields:
            out.append(("E2040", "`%s` is not a component kind" % k))
            return False
        n = len(p["args"]) if p["node"] == "call" else 0
        if n not in (0, len(kind_fields[k])):
            out.append(("E2009", "pattern `%s` gives %d of %d fields" % (k, n, len(kind_fields[k]))))
            return False
        return True

    def one_face(p):
        k = pattern_kind(p)
        n = len(p["args"]) if p["node"] == "call" else 0
        return k in kind_fields and n == len(kind_fields[k])

    def stmt_checks(st):
        if st["node"] in ("move", "deal"):
            dst = st["to"]["zone"] if st["node"] == "move" else st["to"]
            sources.add(dst)
            for zn in (st["from"]["zone"], dst):
                if zn not in zones:
                    out.append(("E2003", "unknown zone `%s`" % zn))
        if st["node"] == "move_one":
            sources.add(st["to"]["zone"])
            if st["to"]["zone"] not in zones:
                out.append(("E2003", "unknown zone `%s`" % st["to"]["zone"]))
            if st["bottom"] and zones.get(st["to"]["zone"], {}).get("ordered") is False:
                out.append(("E2016", "`bottom of` an unordered zone"))
        if st["node"] == "move":
            src = zones.get(st["from"]["zone"])
            pattern = st.get("pattern")
            if pattern is not None and not check_pattern(pattern):
                pattern = None
            if st["bottom"] and zones.get(st["to"]["zone"], {}).get("ordered") is False:
                out.append(("E2016", "`bottom of` an unordered zone"))
            if src and not src["ordered"] and st["amount"] != "all":
                k = kinds.get(src["name"], set())
                if pattern is not None:
                    if not one_face(pattern) and pattern_kind(pattern) in cards:
                        out.append(("E2015", "ambiguous move from `%s`: the pattern does not fix one face" % src["name"]))
                elif len(k) > 1 or (k & cards):
                    out.append(("E2015", "ambiguous move from `%s`" % src["name"]))
        if st["node"] == "deal":
            z = zones.get(st["to"])
            if z is not None and z["per"] != "player":
                out.append(("E2022", "`deal` target is not a `per player` zone"))
        if st["node"] == "shuffle":
            z = zones.get(st["zone"]["zone"])
            if z is not None and not z["ordered"]:
                out.append(("E2016", "shuffle of an unordered zone"))

    for _, stmts in all_statement_blocks(ast):
        walk_statements(stmts, stmt_checks)
        for st, src in component_origins(stmts, zones):
            if src is None:
                out.append(("E2046", "`move x to %s`: `x` is not a component of a known zone" % st["to"]["zone"]))

    def expr_checks(e):
        if e["node"] == "call" and e["callee"] in ("top", "at") and e["args"]:
            a = e["args"][0]
            zn = a["name"] if a["node"] == "name" else a.get("callee")
            z = zones.get(zn)
            if e["callee"] == "top" and z is not None and not z["ordered"]:
                out.append(("E2016", "`top` of an unordered zone"))
            if z is None:
                out.append(("E2003", "unknown zone `%s`" % zn))
            if e["callee"] == "at" and len(e["args"]) != 2:
                out.append(("E2009", "`at` takes a zone and a position"))
        if e["node"] == "call" and e["callee"] == "count" and len(e["args"]) == 2:
            check_pattern(e["args"][1])
        if e["node"] == "comprehension":
            is_var = e["body"] == {"node": "name", "name": e["var"]}
            if e["callee"] in ("count", "connected") and not is_var:
                out.append(("E2009", "`%s(...)` takes a filtered set: its body must be `%s`" % (e["callee"], e["var"])))
            if e["callee"] == "count" and e["filter"] is None:
                out.append(("E2009", "`count(x for x in s)` without `if`: write `count(s)`"))
            want = {"connected": 2}.get(e["callee"], 0)
            if len(e["args"]) != want:
                out.append(("E2009", "`%s` takes %d arguments before the comprehension" % (e["callee"], want)))

    walk_expr(ast, expr_checks)
    for z in ast["zones"]:
        if z["name"] not in sources:
            out.append(("E2017", "zone `%s` has no source" % z["name"]))
    # actor (E2012): not in setup, invariants or procedures
    def actor_check(where):
        def f(e):
            if e["node"] == "name" and e["name"] == "actor":
                out.append(("E2012", "`actor` is not available in %s" % where))
        return f

    walk_expr(ast["setup"], actor_check("setup"))
    walk_expr(ast["invariants"], actor_check("invariants"))
    for p in ast["procedures"]:
        walk_expr(p["body"], actor_check("procedure `%s`" % p["name"]))
    # turn (E2004, E2024, E2018, E2047)
    actions = {a["name"] for a in ast["actions"]}
    offered = set()
    for s in (ast["turn"] or {"steps": []})["steps"]:
        names = list(s["choose"]) + ([s["otherwise"]] if s.get("otherwise") else [])
        for n in names:
            if n not in actions:
                out.append(("E2004", "unknown action `%s`" % n))
        for n in set(names):
            if names.count(n) > 1:
                out.append(("E2024", "action `%s` listed twice" % n))
        offered |= set(names)
        if s.get("repeat") and s.get("when") is None:
            out.append(("E2047", "step `%s` repeats but has no `when:`" % s["name"]))
    for a in ast["actions"]:
        if a["name"] not in offered:
            out.append(("E2018", "action `%s` is never offered" % a["name"]))
    # E2026
    for c in ast["end"]:
        if c["outcome"]["kind"] == "by_score" and ast["scoring"] is None:
            out.append(("E2026", "`by_score` without `scoring`"))
    # rows (E2043, E2044), edge fields (E2045)
    for c in ast["components"]:
        if c["node"] == "card" and c.get("faces") is not None:
            seen_faces = []
            for r in c["faces"]:
                if len(r["values"]) != len(c["fields"]):
                    out.append(("E2043", "card `%s`: a face has %d values, the card has %d fields"
                                % (c["name"], len(r["values"]), len(c["fields"]))))
                if r["values"] in seen_faces:
                    out.append(("E2044", "card `%s`: two equal faces" % c["name"]))
                seen_faces.append(r["values"])
    for b in ast["board"]:
        if b["node"] != "graph":
            continue
        for t in b["edges"]:
            for f in t.get("fields", []):
                if f["name"] in ("a", "b"):
                    out.append(("E2045", "edge type `%s` has a field `%s`" % (t["name"], f["name"])))
            for x in t["edges"]:
                if len(x.get("values", [])) != len(t.get("fields", [])):
                    out.append(("E2043", "edge `%s` has %d values, `%s` has %d fields"
                                % (x["name"], len(x["values"]), t["name"], len(t["fields"]))))
    table_checks(ast, out)
    procedure_checks(ast, out)
    type_checks(ast, out)
    # E2030
    ids = list(assume_ids)
    for i in set(ids):
        if ids.count(i) > 1:
            out.append(("E2030", "duplicate assumption id `%s`" % i))
    return out


# -- US-104 (tester) ---------------------------------------------------------
# The rest of section 14.1 for the v0 constructs, written from
# docs/dsl-spec.md (sections 6, 7, 9, 14, 15) and the US-104 brief
# (docs/ux/US-104.md, section 5 "Bez kaskad") without reading rs-dsl. It is
# the second, independent reading used by the differential test
# crates/rs-dsl/tests/us104_t_diff.rs. `validate` above stays as it was, so
# the US-101 and US-207 spec checks keep their meaning.
#
# Still partial: no full type checker (E2008, E2010), no arity of the
# predeclared functions (E2009) and E2013 only for `copies`. US104_COVERED
# lists the codes it decides for files without the US-207 constructs; the
# differential test compares only those.

US104_COVERED = frozenset("""
E2001 E2002 E2003 E2004 E2005 E2006 E2007 E2011 E2014 E2016 E2017 E2018
E2019 E2020 E2021 E2022 E2023 E2024 E2025 E2026 E2027 E2028 E2029 E2030
E2031 E2032 E2033 E2034 E2038 E2039 W2101 W2102 W2103
""".split())

MAX_COMBINATIONS = 65_536
MAX_COMPONENTS = 1_048_576
NAME_ERRORS = ("E2002", "E2003", "E2004", "E2005")
WHOLE_FILE_ANALYSES = ("E2017", "E2018", "W2102")
FUNCTIONS = ("count", "top", "at", "next", "seat", "min", "max", "any", "all", "sum",
             "neighbors", "adjacent")
ZONE_ARG_FUNCTIONS = ("count", "top", "at")


class _NoValue(Exception):
    pass


def _assumes(node, out):
    if isinstance(node, dict):
        for k, v in node.items():
            if k == "assume" and isinstance(v, list):
                out.extend(a["id"] for a in v)
            else:
                _assumes(v, out)
    elif isinstance(node, list):
        for v in node:
            _assumes(v, out)
    return out


def _const(ast, e, players, fields=None):
    """Section 6.5 with default params; raises _NoValue."""
    params = {p["name"]: p["default"] for p in ast["params"]}
    fields = fields or {}
    k = e["node"]
    if k in ("int", "bool"):
        return e["value"]
    if k == "paren":
        return _const(ast, e["expr"], players, fields)
    if k == "unary":
        v = _const(ast, e["operand"], players, fields)
        return (not v) if e["op"] == "not" else -v
    if k == "name":
        if e["name"] in fields:
            return fields[e["name"]]
        if e["name"] in params:
            return _const(ast, params[e["name"]], players)
        if e["name"] in value_types(ast):
            return e["name"]
        raise _NoValue()
    if k == "binary":
        op = e["op"]
        a = _const(ast, e["left"], players, fields)
        if op == "and" and a is False:
            return False
        if op == "or" and a is True:
            return True
        b = _const(ast, e["right"], players, fields)
        if op in ("and", "or"):
            if not isinstance(a, bool) or not isinstance(b, bool):
                raise _NoValue()  # a type error (E2008), not a value
            return b
        if op in ("==", "!="):
            if type(a) is not type(b):
                raise _NoValue()
        elif type(a) is not int or type(b) is not int:
            raise _NoValue()
        if op in ("/", "mod"):
            if b == 0:
                raise _NoValue()
            return a // b if op == "/" else a % b
        return {"+": lambda: a + b, "-": lambda: a - b, "*": lambda: a * b, "==": lambda: a == b,
                "!=": lambda: a != b, "<": lambda: a < b, "<=": lambda: a <= b, ">": lambda: a > b,
                ">=": lambda: a >= b}[op]()
    if k == "in_range":
        v = _const(ast, e["value"], players, fields)
        return _const(ast, e["min"], players, fields) <= v <= _const(ast, e["max"], players, fields)
    if k == "call" and e["callee"] == "count" and e["args"] == [{"node": "name", "name": "players"}]:
        return players
    if k == "call" and e["callee"] in ("min", "max") and len(e["args"]) == 2:
        a, b = (_const(ast, x, players, fields) for x in e["args"])
        return min(a, b) if e["callee"] == "min" else max(a, b)
    raise _NoValue()


def _int(ast, e, players, fields=None):
    v = _const(ast, e, players, fields)
    if type(v) is not int:
        raise _NoValue()  # a type error (E2008), not a value
    return v


def _is_constant(ast, e, fields=()):
    """Section 6.5, syntactically: no state, no locals, no actor."""
    allowed = {p["name"] for p in ast["params"]} | set(value_types(ast)) | set(fields)
    ok = [True]

    def walk(x):
        if isinstance(x, dict):
            if x.get("node") == "name" and x["name"] not in allowed:
                ok[0] = False
            if x.get("node") == "call":
                if x["callee"] == "count" and x["args"] == [{"node": "name", "name": "players"}]:
                    return
                if x["callee"] not in ("min", "max"):
                    ok[0] = False
            if x.get("node") == "comprehension":
                ok[0] = False
            for v in x.values():
                walk(v)
        elif isinstance(x, list):
            for v in x:
                walk(v)
    walk(e)
    return ok[0]


def _player_counts(ast):
    p = ast["players"]
    if p is None or not (1 <= p["min"] <= p["max"] <= 64):
        return []
    return list(range(p["min"], p["max"] + 1))


def _type_size(ast, typ, players):
    """Number of values of a finite type, or None."""
    if typ["node"] == "bool_type":
        return 2
    if typ["node"] == "int_type":
        lo, hi = _int(ast, typ["min"], players), _int(ast, typ["max"], players)
        return max(0, hi - lo + 1)
    if typ["name"] == "player":
        return players
    vals = finite_values(ast, typ)
    return None if vals is None else len(vals)


class _Scope:
    """Name resolution of sections 6.1, 6.2 and 8.4 (E2002, E2003, E2005)."""

    def __init__(self, ast, out):
        self.ast, self.out = ast, out
        self.zones = {z["name"]: z for z in ast["zones"]}
        self.counters = {c["name"] for c in ast["components"] if c["node"] == "counter"}
        self.params = {p["name"] for p in ast["params"]}
        self.values = set(value_types(ast))
        self.types = {"player"} | {c["name"] for c in ast["components"] if c["node"] == "enum"}
        for b in ast["board"]:
            if b["node"] == "graph":
                self.types |= {n["name"] for n in b["nodes"]} | {t["name"] for t in b["edges"]}
            else:
                self.types.add(b["cell"])
        self.cells = {b["cell"] for b in ast["board"] if b["node"] == "grid"}
        self.globals = {n for n, _ in global_names(ast)}
        self.used = set()

    def known(self, n, locals_):
        # Any declared name is known: a component kind, an action or a step
        # where a value belongs is a type error (E2008), not an unknown name.
        return n in locals_ or n in self.globals or n in PREDECLARED or n in FUNCTIONS or n == "players"

    def bind(self, name, locals_):
        """A new local (section 6.2): it must not equal a visible local
        (globals are E2007 in `validate`)."""
        if name in locals_ and name not in self.globals:
            self.out.append(("E2007", "local `%s` hides another local" % name))
        return locals_ | {name}

    def zone_ref(self, ref, locals_):
        z = ref["zone"]
        self.used.add(z)
        if z not in self.zones:
            self.out.append(("E2003", "unknown zone `%s`" % z))
        if ref.get("key") is not None:
            self.expr(ref["key"], locals_)

    def expr(self, e, locals_):
        if not isinstance(e, dict) or "node" not in e:
            return
        k = e["node"]
        if k == "name":
            self.used.add(e["name"])
            if not self.known(e["name"], locals_):
                self.out.append(("E2002", "unknown name `%s`" % e["name"]))
            return
        if k == "call":
            c = e["callee"]
            self.used.add(c)
            if c in ZONE_ARG_FUNCTIONS and e["args"]:
                first = e["args"][0]
                zn = first["name"] if first["node"] == "name" else (
                    first["callee"] if first["node"] == "call" else None)
                if zn is not None and not self.known(zn, locals_) and zn not in FUNCTIONS \
                        and zn not in self.cells:
                    # An unknown zone where `count`, `top` or `at` expects one.
                    self.used.add(zn)
                    self.out.append(("E2003", "unknown zone `%s`" % zn))
                    for a in (first.get("args") or []) + e["args"][1:]:
                        self.expr(a, locals_)
                    return
            if not self.known(c, locals_):
                self.out.append(("E2002", "unknown name `%s`" % c))
            for a in e["args"]:
                self.expr(a, locals_)
            return
        if k == "comprehension":
            self.used.add(e["callee"])
            if not self.known(e["callee"], locals_):
                self.out.append(("E2002", "unknown name `%s`" % e["callee"]))
            for a in e["args"]:
                self.expr(a, locals_)
            self.expr(e["over"], locals_)
            inner = self.bind(e["var"], locals_)
            self.expr(e["body"], inner)
            if e.get("filter") is not None:
                self.expr(e["filter"], inner)
            return
        for v in e.values():
            if isinstance(v, dict):
                self.expr(v, locals_)
            elif isinstance(v, list):
                for x in v:
                    self.expr(x, locals_)

    def type_(self, t):
        if t["node"] == "named_type":
            self.used.add(t["name"])
            if t["name"] not in self.types:
                self.out.append(("E2005", "unknown type `%s`" % t["name"]))
        elif t["node"] == "int_type":
            self.expr(t["min"], set())
            self.expr(t["max"], set())

    def stmts(self, stmts, locals_):
        locals_ = set(locals_)
        for st in stmts or []:
            k = st["node"]
            if k == "move":
                if st["amount"] != "all":
                    self.expr(st["amount"], locals_)
                self.zone_ref(st["from"], locals_)
                self.zone_ref(st["to"], locals_)
            elif k == "deal":
                if st["amount"] != "all":
                    self.expr(st["amount"], locals_)
                self.zone_ref(st["from"], locals_)
                self.used.add(st["to"])
                if st["to"] not in self.zones:
                    self.out.append(("E2003", "unknown zone `%s`" % st["to"]))
            elif k == "shuffle":
                self.zone_ref(st["zone"], locals_)
            elif k == "let":
                self.expr(st["value"], locals_)
                locals_ = self.bind(st["name"], locals_)
            elif k == "let_roll":
                self.expr(st["min"], locals_)
                self.expr(st["max"], locals_)
                locals_ = self.bind(st["name"], locals_)
            elif k == "assign":
                t = st["target"]
                self.used.add(t["name"])
                if not self.known(t["name"], locals_):
                    self.out.append(("E2002", "unknown name `%s`" % t["name"]))
                if t["key"] is not None:
                    self.expr(t["key"], locals_)
                self.expr(st["value"], locals_)
            elif k == "if":
                for br in st["branches"]:
                    self.expr(br["cond"], locals_)
                    self.stmts(br["body"], locals_)
                if st["else"]:
                    self.stmts(st["else"]["body"], locals_)
            elif k == "for":
                self.expr(st["over"], locals_)
                self.stmts(st["body"], self.bind(st["var"], locals_))


def validate_us104(ast):
    """Return a list of (code, message) for the v0 checks of section 14.1."""
    out = list(validate(ast, _assumes(ast, [])))
    # `validate` reports E2003 for zones of moves, starts and `top`; the
    # scope below reports them again, together with the other names.
    out = [(c, m) for c, m in out if c != "E2003"]
    zones = {z["name"]: z for z in ast["zones"]}
    counters = {c["name"]: c for c in ast["components"] if c["node"] == "counter"}
    params = {p["name"]: p for p in ast["params"]}
    counts = _player_counts(ast)
    if ast["players"] is not None and not counts:
        out.append(("E2029", "invalid player count"))
    # Names (E2002, E2003, E2005) and the uses for W2102.
    scope = _Scope(ast, out)
    for c in ast["components"]:
        if c["node"] == "card":
            for f in c["fields"]:
                scope.type_(f["type"])
        if c["node"] in ("token", "card"):
            if c.get("copies") is not None:
                scope.expr(c["copies"], {f["name"] for f in c.get("fields") or []})
            scope.zone_ref(c["start"], set())
        if c["node"] == "counter":
            for x in (c["min"], c["max"], c["default"]):
                scope.expr(x, set())
    for b in ast["board"]:
        if b["node"] == "grid":
            scope.expr(b["width"], set())
            scope.expr(b["height"], set())
    for d in list(ast["zones"]) + list(counters.values()):
        if d["per"] is not None:
            scope.used.add(d["per"])
    scope.stmts(ast["setup"], set())
    for s in (ast["turn"] or {"steps": []})["steps"]:
        if s.get("when") is not None:
            scope.expr(s["when"], set())
    for a in ast["actions"]:
        for p in a["params"]:
            scope.type_(p["type"])
        locs = set()
        for p in a["params"]:
            locs = scope.bind(p["name"], locs)
        for r in a["require"]:
            scope.expr(r, locs)
        scope.stmts(a["cost"], locs)
        scope.stmts(a["effect"], locs)
    for t in ast["triggers"] + ast["end"]:
        locs = {t["per"]} if t["per"] else set()
        if t["per"]:
            scope.used.add(t["per"])
        if t["node"] == "trigger":
            if t["on"]["zone"] is not None:
                scope.zone_ref(t["on"]["zone"], locs)
            if t["when"] is not None:
                scope.expr(t["when"], locs)
            scope.stmts(t["effect"], locs)
        else:
            scope.expr(t["when"], locs)
            if t["outcome"]["player"] is not None:
                scope.expr(t["outcome"]["player"], locs)
    if ast["scoring"]:
        scope.stmts(ast["scoring"]["final"], set())
        scope.used |= set(ast["scoring"]["rank_by"])
    for i in ast["invariants"]:
        scope.expr(i["expr"], set())
    # E2027 for `per` keys that name a declaration that is not a type, E2005
    # for unknown ones and for the predeclared names other than `player`
    # (they are not declarations of the game; `validate` reports unknown keys
    # of conditions and triggers already).
    declared = {n for n, _ in global_names(ast)}
    for d in list(ast["zones"]) + list(counters.values()) + list(ast["end"]) + list(ast["triggers"]):
        k = d["per"]
        if k is None or k in scope.types:
            continue
        if k in declared:
            out.append(("E2027", "invalid `per` key `%s`" % k))
        elif d["node"] in ("zone", "counter") or k in PREDECLARED:
            out.append(("E2005", "invalid `per` key `%s`" % k))
    # E2014 for params (section 7.2) and counters (7.4), with default params.
    for p in ast["params"]:
        t = p["type"]
        if t["node"] != "int_type":
            continue
        lo, hi = _int(ast, t["min"], 1), _int(ast, t["max"], 1)
        d = p["default"]
        dv = d["value"] if d["node"] == "int" else (-d["operand"]["value"] if d["node"] == "unary" else None)
        if lo > hi:
            out.append(("E2014", "empty range of param `%s`" % p["name"]))
        elif dv is not None and not lo <= dv <= hi:
            out.append(("E2014", "default of param `%s` outside its range" % p["name"]))
    for c in counters.values():
        try:
            lo, hi, d = (_int(ast, x, counts[0] if counts else 1) for x in (c["min"], c["max"], c["default"]))
        except _NoValue:
            continue
        if lo > hi or not lo <= d <= hi:
            out.append(("E2014", "counter `%s`: empty range or default outside it" % c["name"]))
    # E2013 for `copies`; E2033, E2034, E2028, E2014 of action ranges and
    # E2032 with default params, for every player count (section 14).
    reported = set()

    def once(code, what, message):
        if (code, what) not in reported:
            reported.add((code, what))
            out.append((code, message))
    for c in ast["components"]:
        if c["node"] in ("token", "card") and c.get("copies") is not None:
            if not _is_constant(ast, c["copies"], [f["name"] for f in c.get("fields") or []]):
                out.append(("E2013", "`copies` of `%s` is not constant" % c["name"]))
    for n in counts:
        total = 0
        for c in ast["components"]:
            if c["node"] not in ("token", "card"):
                continue
            faces = [{}]
            for f in c.get("fields") or []:
                vals = finite_values(ast, f["type"])
                if vals is None:
                    faces = []
                    break
                faces = [dict(x, **{f["name"]: v}) for x in faces for v in vals]
            for face in faces:
                try:
                    k = 1 if c.get("copies") is None else _int(ast, c["copies"], n, face)
                except _NoValue:
                    continue
                if k < 0:
                    once("E2034", c["name"], "negative `copies` for `%s`" % c["name"])
                total += max(k, 0)
        if total > MAX_COMPONENTS:
            once("E2033", "", "%d components" % total)
        for a in ast["actions"]:
            size = 1
            try:
                for p in a["params"]:
                    s = _type_size(ast, p["type"], n)
                    if s is None:
                        raise _NoValue()
                    if p["type"]["node"] == "int_type" and s == 0:
                        once("E2014", a["name"], "empty range in action `%s`" % a["name"])
                    size *= s
            except _NoValue:
                continue
            if size > MAX_COMBINATIONS:
                once("E2028", a["name"], "action `%s` has %d combinations" % (a["name"], size))
        for b in ast["board"]:
            if b["node"] == "grid":
                try:
                    w, h = _int(ast, b["width"], n), _int(ast, b["height"], n)
                except _NoValue:
                    continue
                if w < 1 or h < 1:
                    once("E2032", b["name"], "invalid grid size")
    # E2031 (section 7.5).
    for b in ast["board"]:
        if b["node"] != "graph":
            continue
        nodes = {v for n in b["nodes"] for v in n["values"]}
        for t in b["edges"]:
            for x in t["edges"]:
                if x["a"] == x["b"] or x["a"] not in nodes or x["b"] not in nodes:
                    out.append(("E2031", "invalid edge `%s`" % x["name"]))
    # E2020, E2021 (cost), E2039 in every block.
    unknown = {m.split("`")[1] for c, m in out if c == "E2002"}

    def stmt_checks(where):
        def f(st):
            # An unknown target is E2002 (above), not E2020.
            if st["node"] == "assign" and st["target"]["name"] not in counters \
                    and st["target"]["name"] not in unknown:
                out.append(("E2020", "cannot assign to `%s`" % st["target"]["name"]))
            if where == "cost" and st["node"] not in ("move", "move_one", "assign"):
                out.append(("E2021", "`%s` is not allowed in `cost`" % st["node"]))
            if st["node"] == "deal" and st["from"]["zone"] == st["to"]:
                out.append(("E2039", "deal source is an instance of its target"))
        return f
    for a in ast["actions"]:
        # `cost` takes nothing compound: a nested block is itself the
        # error, so only the top level of `cost` is checked for E2021.
        for st in a["cost"] or []:
            stmt_checks("cost")(st)
        walk_statements(a["effect"], stmt_checks("effect"))
    for name, stmts in all_statement_blocks(ast):
        if not name.startswith("action "):
            walk_statements(stmts, stmt_checks(name))
    if ast["scoring"]:
        for n in ast["scoring"]["rank_by"]:
            c = counters.get(n)
            if c is None or c["per"] != "player":
                out.append(("E2025", "`rank_by` entry `%s` is not a `per player` counter" % n))
    # E2038 (section 7.10).
    for t in ast["triggers"]:
        ev = t["on"]
        if ev["event"] != "emptied" or ev["zone"] is None or ev["zone"]["zone"] not in zones:
            continue
        z, key = zones[ev["zone"]["zone"]], ev["zone"]["key"]
        if (z["per"] is None) != (key is None):
            out.append(("E2038", "`emptied` needs a fixed zone instance"))
        elif key is not None and key != {"node": "name", "name": t["per"]} and not _is_constant(ast, key):
            out.append(("E2038", "`emptied` needs a fixed zone instance"))
    # W2101: one per `@assume` (section 3.5).
    for i in _assumes(ast, []):
        out.append(("W2101", "unresolved assumption `%s`" % i))
    # W2102 (section 14.1, Hygiene): params, zones, enums, counters.
    used = scope.used
    for p in ast["params"]:
        if p["name"] not in used:
            out.append(("W2102", "param `%s` is never used" % p["name"]))
    for z in ast["zones"]:
        if z["name"] not in used:
            out.append(("W2102", "zone `%s` is never used" % z["name"]))
    for c in ast["components"]:
        if c["node"] == "enum" and c["name"] not in used and not (set(c["values"]) & used):
            out.append(("W2102", "enum `%s` is never used" % c["name"]))
        if c["node"] == "counter" and c["name"] not in used:
            out.append(("W2102", "counter `%s` is never used" % c["name"]))
    # W2103: a `require` condition that is constant `false` with defaults.
    for a in ast["actions"]:
        for r in a["require"]:
            if not _is_constant(ast, r):
                continue
            try:
                if _const(ast, r, counts[0] if counts else 1) is False:
                    out.append(("W2103", "condition is always false, action `%s` can never be legal" % a["name"]))
            except _NoValue:
                pass
    # No cascades (brief, section 5): a name error switches off E2017,
    # E2018 and W2102.
    if any(c in NAME_ERRORS for c, _ in out):
        out = [(c, m) for c, m in out if c not in WHOLE_FILE_ANALYSES]
    return out
