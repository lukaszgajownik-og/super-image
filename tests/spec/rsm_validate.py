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
