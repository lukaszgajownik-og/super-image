# US-101 D-6: a partial static validator, written from docs/dsl-spec.md
# sections 6.1, 6.2, 7, 9.1, 14.1 and 14.2. It implements only the checks
# that section 17.1 claims for the two examples, so that those claims are
# tested instead of asserted. It is not US-104.

from rsm_lexer import PREDECLARED

REQUIRED_SECTIONS = ["game", "players", "turn", "actions", "end"]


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
    for key, what in (("actions", "action"), ("triggers", "trigger"), ("end", "condition"),
                      ("invariants", "invariant"), ("goals", "goal")):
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


def zone_kinds(ast):
    """Section 14.2: smallest sets closed under start and move/deal."""
    kinds = {z["name"]: set() for z in ast["zones"]}
    for c in ast["components"]:
        if c["node"] in ("token", "card") and c["start"]["zone"] in kinds:
            kinds[c["start"]["zone"]].add(c["name"])
    edges = []
    for _, stmts in all_statement_blocks(ast):
        def f(st):
            if st["node"] == "move":
                edges.append((st["from"]["zone"], st["to"]["zone"]))
            elif st["node"] == "deal":
                edges.append((st["from"]["zone"], st["to"]))
        walk_statements(stmts, f)
    changed = True
    while changed:
        changed = False
        for a, b in edges:
            if a in kinds and b in kinds and not kinds[a] <= kinds[b]:
                kinds[b] |= kinds[a]
                changed = True
    return kinds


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
    # E2007: locals (section 6.2): action parameters, let, for, comprehension
    # variables and `per` keys of conditions and triggers.
    for a in ast["actions"]:
        for p in a["params"]:
            if p["name"] in globals_:
                out.append(("E2007", "parameter `%s` of `%s` hides another name" % (p["name"], a["name"])))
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

    def stmt_checks(st):
        if st["node"] in ("move", "deal"):
            dst = st["to"]["zone"] if st["node"] == "move" else st["to"]
            sources.add(dst)
            for zn in (st["from"]["zone"], dst):
                if zn not in zones:
                    out.append(("E2003", "unknown zone `%s`" % zn))
        if st["node"] == "move":
            src = zones.get(st["from"]["zone"])
            if st["bottom"] and zones.get(st["to"]["zone"], {}).get("ordered") is False:
                out.append(("E2016", "`bottom of` an unordered zone"))
            if src and not src["ordered"] and st["amount"] != "all":
                k = kinds.get(src["name"], set())
                if len(k) > 1 or (k & cards):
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

    def top_check(e):
        if e["node"] == "call" and e["callee"] == "top" and e["args"]:
            a = e["args"][0]
            zn = a["name"] if a["node"] == "name" else a.get("callee")
            z = zones.get(zn)
            if z is not None and not z["ordered"]:
                out.append(("E2016", "`top` of an unordered zone"))
            if z is None:
                out.append(("E2003", "unknown zone `%s`" % zn))

    walk_expr(ast, top_check)
    for z in ast["zones"]:
        if z["name"] not in sources:
            out.append(("E2017", "zone `%s` has no source" % z["name"]))
    # actor (E2012): not in setup or invariants
    def actor_check(where):
        def f(e):
            if e["node"] == "name" and e["name"] == "actor":
                out.append(("E2012", "`actor` is not available in %s" % where))
        return f

    walk_expr(ast["setup"], actor_check("setup"))
    walk_expr(ast["invariants"], actor_check("invariants"))
    # turn (E2004, E2024, E2018)
    actions = {a["name"] for a in ast["actions"]}
    offered = set()
    for s in (ast["turn"] or {"steps": []})["steps"]:
        for n in s["choose"]:
            if n not in actions:
                out.append(("E2004", "unknown action `%s`" % n))
        for n in set(s["choose"]):
            if s["choose"].count(n) > 1:
                out.append(("E2024", "action `%s` listed twice" % n))
        offered |= set(s["choose"])
    for a in ast["actions"]:
        if a["name"] not in offered:
            out.append(("E2018", "action `%s` is never offered" % a["name"]))
    # E2026
    for c in ast["end"]:
        if c["outcome"]["kind"] == "by_score" and ast["scoring"] is None:
            out.append(("E2026", "`by_score` without `scoring`"))
    # E2030
    ids = list(assume_ids)
    for i in set(ids):
        if ids.count(i) > 1:
            out.append(("E2030", "duplicate assumption id `%s`" % i))
    return out
