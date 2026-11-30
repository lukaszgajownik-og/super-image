# US-101 D-5 D-9: independent recursive-descent parser for the Rulesmith DSL
# v0, written from docs/dsl-spec.md sections 3 - 5 and 13. It produces the
# canonical AST of section 13 (without spans and without `//` comment trivia;
# `@assume` above properties and sections lands in `property_trivia` and
# `section_trivia` as in 13.1)
# and the parser diagnostics E1xxx of section 15.1, with the AST shape and
# the first-error rulings US-102 settled in sections 3.3, 3.5 and 13. Restrictions that the
# EBNF does not express (E1016, E1017, E1022 - E1028, E1031, E1034) are
# implemented here. Standard library only; run with `python3 -I`.
# US-207 D-1 D-11: also the extensions for Ticket to Ride (tables, `faces`,
# edge fields, step guards, `otherwise`, procedures and `do`, patterns,
# `move x to z`, filters and graph functions) with the AST of section 13.4,
# and E1039 - E1041.

from rsm_lexer import DslError, lex

# Section 13.1: nodes that own a block of properties or sub-blocks.
PROPERTY_TRIVIA_OWNERS = {
    "token", "card", "grid", "zone", "step", "action", "trigger", "condition",
}

SECTIONS = [
    "game", "params", "players", "components", "board", "zones", "setup",
    "turn", "actions", "procedures", "triggers", "end", "scoring", "invariants", "goals",
]

LOOP_WORDS = ("while", "loop", "break", "continue")

CMP_OPS = ("==", "!=", "<", "<=", ">", ">=")

# Section 5.2: block -> (items in order, required items, repeatable items).
# Items are property keys or the keyword that opens a sub-block or
# declaration. "node"/"step" are repeatable declarations.
BLOCK_RULES = {
    "game": (["title"], ["title"], []),
    "players": (["count"], ["count"], []),
    "token": (["copies", "start"], ["start"], []),
    "card": (["copies", "start", "faces"], ["start"], []),
    "graph": (["node", "edge"], ["node"], ["node", "edge"]),
    "grid": (["cell", "width", "height"], ["cell", "width", "height"], []),
    "zone": (["visibility", "ordered"], ["visibility"], []),
    "turn": (["order", "step"], ["order", "step"], ["step"]),
    "step": (["when", "repeat", "choose", "otherwise"], ["choose"], []),
    "action": (["require", "cost", "effect"], [], []),
    "trigger": (["on", "when", "effect"], ["on", "effect"], []),
    "condition": (["when", "outcome"], ["when", "outcome"], []),
    "scoring": (["final", "rank_by"], ["rank_by"], []),
}


def err(code, msg, tok):
    return DslError(code, msg, tok.line, tok.col)


class Parser:
    def __init__(self, tokens):
        self.t = tokens
        self.i = 0
        self.in_goals = False
        self.lost_trivia = []
        # US-207 constructs this parse entered (section 13.4, 18.1), in
        # order, whether the file then parses or not. Lets the corpus of
        # rs-dsl tell US-207 syntax (US-208) from the syntax of US-101.
        self.us207 = []
        self.last_pt = None
        self.cur_keys = ()

    # -- token helpers ---------------------------------------------------
    @property
    def tok(self):
        return self.t[self.i]

    def peek(self, k=1):
        j = min(self.i + k, len(self.t) - 1)
        return self.t[j]

    def at(self, kind, text=None):
        t = self.tok
        return t.kind == kind and (text is None or t.text == text)

    def at_kw(self, *words):
        return self.tok.kind == "KW" and self.tok.text in words

    def at_p(self, *ps):
        return self.tok.kind == "PUNCT" and self.tok.text in ps

    def advance(self):
        t = self.tok
        if t.kind != "EOF":
            self.i += 1
        return t

    def unexpected(self, expected):
        t = self.tok
        # A token that has a code of its own wherever it is out of place.
        if t.kind in ("PERCENT", "PP"):
            return err("E1021", "percent or `pp` outside `goals`", t)
        if t.kind == "DOC":
            return err("E1031", "doc comment not followed by a declaration", t)
        if t.kind == "ANNOTATION":
            return err("E1029", "`@assume` not directly above an item", t)
        found = {"NL": "end of line", "EOF": "end of file"}.get(t.kind, "`%s`" % t.text)
        return err("E1010", "unexpected token (expected %s, found %s)" % (expected, found), t)

    def expect_p(self, p):
        if not self.at_p(p):
            raise self.unexpected("`%s`" % p)
        return self.advance()

    def expect_kw(self, w):
        if not self.at_kw(w):
            raise self.unexpected("`%s`" % w)
        return self.advance()

    def ident(self, what="a name"):
        t = self.tok
        if t.kind == "IDENT":
            return self.advance().text
        if t.kind == "KW":
            raise err("E1018", "keyword `%s` used as a name" % t.text, t)
        raise self.unexpected(what)

    def skip_nl(self):
        n = 0
        while self.at("NL"):
            self.advance()
            n += 1
        return n

    # -- file --------------------------------------------------------------
    def parse_file(self):
        self.skip_nl()
        self.expect_kw("dsl")
        if not self.at("INT"):
            raise err("E1002", "missing DSL version header", self.tok)
        version = self.advance().value
        root = {
            "dsl": version, "header_comments": [], "header_trailing_comment": None,
            "section_trivia": {}, "game": None, "params": [],
            "players": None, "components": [], "board": [], "zones": [],
            "setup": [], "turn": None, "actions": [], "procedures": [], "triggers": [],
            "end": [], "scoring": None, "invariants": [], "goals": [],
            "end_comments": [],
        }
        if not (self.at("NL") or self.at("EOF")):
            raise err("E1035", "more than one item on a line", self.tok)
        seen = []
        while True:
            self.skip_nl()
            if self.at("EOF"):
                break
            doc, assume, first = self.prefix()
            t = self.tok
            if t.kind == "KW" and t.text in SECTIONS:
                name = t.text
            elif t.kind in ("KW", "IDENT"):
                raise err("E1024", "unknown section `%s`" % t.text, t)
            else:
                raise self.unexpected("a section")
            if name in seen:
                raise err("E1023", "duplicate section `%s`" % name, t)
            later = [s for s in seen if SECTIONS.index(s) > SECTIONS.index(name)]
            if later:
                raise err("E1022", "section out of order: move `%s` above `%s`" % (name, later[0]), t)
            seen.append(name)
            if doc is not None and name != "game":
                raise err("E1031", "doc comment not followed by a declaration", first)
            if assume and name != "game":
                root["section_trivia"][name] = trivia(assume, end=True)
            self.section(name, root, doc, assume)
            self.end_of_item_line()
        return root

    def end_of_item_line(self):
        """Section 3.3: after an item its line ends; `}` there is E1010, any
        other token a second item (E1035)."""
        if self.at("NL") or self.at("EOF"):
            return
        if self.at_p("}"):
            raise self.unexpected("end of line")
        raise err("E1035", "more than one item on a line", self.tok)

    def prefix(self):
        """( DOC NL )* ( ANNOTATION NL )*"""
        docs = []
        assume = []
        first = self.tok
        while self.at("DOC"):
            docs.append(self.advance().value)
            if not self.at("NL"):
                raise self.unexpected("end of line")
            self.advance()
        while self.at("ANNOTATION"):
            ident, text = self.advance().value
            assume.append({"id": ident, "text": text})
            if not self.at("NL"):
                raise self.unexpected("end of line")
            self.advance()
        if self.at("DOC"):
            raise err("E1031", "doc comment not followed by a declaration", self.tok)
        if self.at("NL"):
            # A blank or comment line between a prefix and its item.
            if docs:
                raise err("E1031", "doc comment not followed by a declaration", first)
            if assume:
                raise err("E1029", "`@assume` not directly above an item", first)
        doc = "\n".join(docs) if docs else None
        return doc, assume, first

    # -- blocks ------------------------------------------------------------
    def open_brace(self):
        if self.at("NL"):
            j = self.i
            while self.t[j].kind == "NL":
                j += 1
            if self.t[j].kind == "PUNCT" and self.t[j].text == "{":
                raise err("E1011", "`{` must be on the same line as its header", self.t[j])
        self.expect_p("{")

    def block(self, item, kind=None, decls=()):
        """block(X). `item(doc, assume)` parses one X and returns
        (key, node); `decls` lists item keys that may take a doc comment."""
        if kind is not None:
            inner = item
            allowed = BLOCK_RULES[kind][0]

            def item(doc, assume):
                start = self.tok
                saved = self.cur_keys
                self.cur_keys = allowed
                try:
                    key, node = inner(doc, assume)
                finally:
                    self.cur_keys = saved
                if key not in allowed:
                    raise err("E1026", "unknown property `%s` for this block" % key, start)
                return key, node

        self.open_brace()
        items = []
        pt = {}
        if self.at_p("}"):
            # `{}`: the grammar has no empty one-line block.
            raise self.unexpected("an item or end of line")
        if not self.at("NL"):
            key, node = item(None, [])
            items.append((key, node, self.tok))
            # Section 3.3: in a one-line block a token other than `}` is a
            # second item; the end of the line is E1010.
            if not self.at_p("}"):
                if self.at("NL") or self.at("EOF"):
                    raise self.unexpected("`}`")
                raise err("E1035", "more than one item on a line", self.tok)
            self.advance()
        else:
            self.skip_nl()
            while not self.at_p("}"):
                if self.at("EOF"):
                    raise self.unexpected("`}`")
                doc, assume, first = self.prefix()
                if self.at_p("}"):
                    if doc is not None:
                        raise err("E1031", "doc comment not followed by a declaration", first)
                    raise err("E1029", "`@assume` not directly above an item", first)
                start = self.tok
                self.last_pt = None
                # Section 3.4: a doc comment is checked before the item it is
                # above: statements and conditions never take one, property
                # blocks only above `node`, `edge` and `step`.
                if doc is not None and not decls:
                    raise err("E1031", "doc comment not followed by a declaration", first)
                if doc is not None and kind is not None and not self.at_kw("node", "edge", "step"):
                    raise err("E1031", "doc comment not followed by a declaration", first)
                key, node = item(doc, assume)
                if doc is not None and key not in decls:
                    raise err("E1031", "doc comment not followed by a declaration", first)
                is_node = isinstance(node, dict) and node.get("node") is not None
                if is_node and (key in decls or kind is None):
                    # Declarations carry `doc` and `assume`; statements and
                    # `require` conditions only `assume` (section 13.1).
                    if key in decls:
                        node.setdefault("doc", doc)
                    node.setdefault("assume", assume)
                    if node["node"] in PROPERTY_TRIVIA_OWNERS and self.last_pt is not None:
                        node.setdefault("property_trivia", self.last_pt)
                elif kind is not None and key not in decls and assume:
                    # Section 13.1: trivia of a property or sub-block go to
                    # the `property_trivia` map of the block's owner.
                    pt[key] = trivia(assume, end=key in ("require", "cost", "effect", "final", "faces"))
                elif assume:
                    # Should not happen: every item has a place for trivia.
                    self.lost_trivia.append((key, start.line, assume))
                items.append((key, node, start))
                self.end_of_item_line()
                self.skip_nl()
            self.advance()
        if kind is not None:
            self.check_block(kind, items)
        self.last_pt = pt if kind is not None else None
        return items

    def check_block(self, kind, items):
        order, required, repeat = BLOCK_RULES[kind]
        seen = []
        for key, _, tok in items:
            if key not in order:
                raise err("E1026", "unknown property `%s` for this block" % key, tok)
            if key in seen and key not in repeat:
                raise err("E1025", "duplicate property `%s`" % key, tok)
            if seen and order.index(key) < order.index(seen[-1]):
                raise err("E1028", "block item `%s` out of order" % key, tok)
            seen.append(key)
        for key in required:
            if key not in seen:
                raise err("E1027", "missing required property `%s`" % key, self.t[self.i - 1])

    def prop_key(self):
        """IDENT ':' for property blocks; keyword items return the keyword."""
        t = self.tok
        if t.kind == "IDENT" and self.peek().kind == "PUNCT" and self.peek().text == ":":
            self.advance()
            self.advance()
            return t.text
        if t.kind == "KW":
            return t.text
        if t.kind == "IDENT":
            if t.text in self.cur_keys:
                self.advance()
                raise self.unexpected("`:` after `%s`" % t.text)
            raise err("E1026", "unknown property `%s` for this block" % t.text, t)
        raise self.unexpected("a property")

    # -- sections ----------------------------------------------------------
    def section(self, name, root, doc, assume):
        kwtok = self.advance()
        if name == "game":
            gname = self.ident()
            props = self.block(self.game_item, "game")
            root["game"] = {"name": gname, "title": props[0][1], "doc": doc, "assume": assume,
                            "property_trivia": self.last_pt}
        elif name == "params":
            root["params"] = self.decl_block(["param"], self.param_decl)
        elif name == "players":
            props = self.block(self.players_item, "players")
            root["players"] = dict(props[0][1], property_trivia=self.last_pt)
        elif name == "components":
            root["components"] = self.decl_block(["enum", "table", "token", "card", "counter"], self.component_decl)
        elif name == "board":
            root["board"] = self.decl_block(["graph", "grid"], self.board_decl)
        elif name == "zones":
            root["zones"] = self.decl_block(["zone"], self.zone_decl)
        elif name == "setup":
            root["setup"] = self.stmt_block()
        elif name == "turn":
            items = self.block(self.turn_item, "turn", decls=("step",))
            root["turn"] = {
                "order": [n for k, n, _ in items if k == "order"][0],
                "steps": [n for k, n, _ in items if k == "step"],
                "property_trivia": self.last_pt,
            }
        elif name == "actions":
            root["actions"] = self.decl_block(["action"], self.action_decl)
        elif name == "procedures":
            self.us207.append("procedures")
            root["procedures"] = self.decl_block(["procedure"], self.procedure_decl)
        elif name == "triggers":
            root["triggers"] = self.decl_block(["trigger"], self.trigger_decl)
        elif name == "end":
            root["end"] = self.decl_block(["condition"], self.condition_decl)
        elif name == "scoring":
            items = self.block(self.scoring_item, "scoring")
            d = dict((k, n) for k, n, _ in items)
            root["scoring"] = {"final": d.get("final"), "rank_by": d["rank_by"], "property_trivia": self.last_pt}
        elif name == "invariants":
            root["invariants"] = self.decl_block(["invariant"], self.invariant_decl)
        elif name == "goals":
            self.in_goals = True
            root["goals"] = self.decl_block(["goal"], self.goal_decl)
            self.in_goals = False
        del kwtok

    def decl_block(self, keywords, parse):
        def item(doc, assume):
            if not self.at_kw(*keywords):
                if self.tok.kind == "IDENT" and self.peek().kind == "PUNCT" and self.peek().text == ":":
                    raise err("E1026", "unknown property `%s` for this block" % self.tok.text, self.tok)
                raise self.unexpected(" or ".join("`%s`" % k for k in keywords))
            return self.tok.text, parse()

        return [n for _, n, _ in self.block(item, None, decls=tuple(keywords))]

    def game_item(self, doc, assume):
        key = self.prop_key()
        if key != "title":
            return key, None
        if not self.at("STRING"):
            raise self.unexpected("a string")
        return key, self.advance().value

    def players_item(self, doc, assume):
        key = self.prop_key()
        if key != "count":
            return key, None
        lo = self.int_lit()
        hi = lo
        if self.at_kw("to"):
            self.advance()
            hi = self.int_lit()
        return key, {"min": lo, "max": hi}

    def int_lit(self):
        if not self.at("INT"):
            raise self.unexpected("an integer")
        return self.advance().value

    def signed_int(self):
        neg = False
        if self.at_p("-"):
            self.advance()
            neg = True
        v = {"node": "int", "value": self.int_lit()}
        return {"node": "unary", "op": "-", "operand": v} if neg else v

    def param_decl(self):
        self.expect_kw("param")
        name = self.ident()
        self.expect_p(":")
        if self.at_kw("int"):
            self.advance()
            lo = self.signed_int()
            self.expect_kw("to")
            hi = self.signed_int()
            typ = {"node": "int_type", "min": lo, "max": hi}
        elif self.at_kw("bool"):
            self.advance()
            typ = {"node": "bool_type"}
        else:
            raise self.unexpected("`int` or `bool`")
        self.expect_p("=")
        if self.at_kw("true", "false"):
            default = {"node": "bool", "value": self.advance().text == "true"}
        else:
            default = self.signed_int()
        return {"node": "param", "name": name, "type": typ, "default": default}

    def name_list(self):
        self.open_brace()
        self.skip_nl()
        names = [self.ident()]
        while self.at_p(","):
            self.advance()
            if self.at("NL") or self.at_p("}"):
                break
            names.append(self.ident())
        self.skip_nl()
        self.expect_p("}")
        return names

    def type_(self):
        if self.at_kw("int"):
            self.advance()
            lo = self.arith()
            self.expect_kw("to")
            hi = self.arith()
            return {"node": "int_type", "min": lo, "max": hi}
        if self.at_kw("bool"):
            self.advance()
            return {"node": "bool_type"}
        return {"node": "named_type", "name": self.ident("a type")}

    def fields(self):
        self.expect_p("(")
        if self.at_p(")"):
            return None
        out = []
        while True:
            name = self.ident()
            self.expect_p(":")
            out.append({"name": name, "type": self.type_()})
            if self.at_p(","):
                self.advance()
                if self.at_p(")"):
                    break
                continue
            break
        self.expect_p(")")
        return out

    def component_item(self, doc, assume):
        if self.at_kw("faces"):
            self.us207.append("faces")
            self.advance()

            def face_row(doc, assume):
                return "face", {"node": "face", "values": self.expr_list()}

            return "faces", [n for _, n, _ in self.block(face_row)]
        key = self.prop_key()
        if key == "copies":
            return key, self.expr()
        if key == "start":
            return key, self.zone_ref()
        return key, None

    def expr_list(self):
        out = [self.expr()]
        while self.at_p(","):
            self.advance()
            out.append(self.expr())
        return out

    def table_key(self):
        if self.at_p("-") or self.at("INT"):
            return self.signed_int()
        if self.at_kw("true", "false"):
            return {"node": "bool", "value": self.advance().text == "true"}
        return {"node": "name", "name": self.ident("a key")}

    def component_decl(self):
        kw = self.advance().text
        name = self.ident()
        if kw == "enum":
            return {"node": "enum", "name": name, "values": self.name_list()}
        if kw == "table":
            self.us207.append("table")
            params = self.fields()
            if params is None:
                raise self.unexpected("a parameter")
            self.expect_p(":")
            typ = self.type_()

            def row(doc, assume):
                keys = [self.table_key()]
                while self.at_p(","):
                    self.advance()
                    keys.append(self.table_key())
                self.expect_p(":")
                return "row", {"node": "row", "keys": keys, "value": self.expr()}

            rows = [n for _, n, _ in self.block(row)]
            return {"node": "table", "name": name, "params": params, "type": typ, "rows": rows}
        if kw == "token":
            items = dict((k, n) for k, n, _ in self.block(self.component_item, "token"))
            return {"node": "token", "name": name, "copies": items.get("copies"), "start": items["start"]}
        if kw == "card":
            fields = self.fields()
            if fields is None:
                raise self.unexpected("a field")
            items = dict((k, n) for k, n, _ in self.block(self.component_item, "card"))
            return {"node": "card", "name": name, "fields": fields, "copies": items.get("copies"),
                    "start": items["start"], "faces": items.get("faces")}
        # counter
        per = None
        if self.at_kw("per"):
            self.advance()
            per = self.ident()
        self.expect_p(":")
        self.expect_kw("int")
        lo = self.arith()
        self.expect_kw("to")
        hi = self.arith()
        self.expect_p("=")
        default = self.arith()
        return {"node": "counter", "name": name, "per": per, "min": lo, "max": hi, "default": default}

    def board_decl(self):
        kw = self.advance().text
        name = self.ident()
        if kw == "graph":
            items = self.block(self.graph_item, "graph", decls=("node", "edge"))
            return {
                "node": "graph", "name": name,
                "nodes": [n for k, n, _ in items if k == "node"],
                "edges": [n for k, n, _ in items if k == "edge"],
            }
        items = self.block(self.grid_item, "grid")
        d = dict((k, n) for k, n, _ in items)
        return {"node": "grid", "name": name, "cell": d["cell"], "width": d["width"], "height": d["height"]}

    def graph_item(self, doc, assume):
        if self.at_kw("node"):
            self.advance()
            name = self.ident()
            return "node", {"node": "node_type", "name": name, "values": self.name_list()}
        if self.at_kw("edge"):
            self.advance()
            name = self.ident()
            fields = []
            if self.at_p("("):
                self.us207.append("edge fields")
                fields = self.fields()
                if fields is None:
                    raise self.unexpected("a field")

            def edge_item(doc, assume):
                ename = self.ident()
                self.expect_p(":")
                a = self.ident()
                self.expect_p(",")
                b = self.ident()
                values = []
                while self.at_p(","):
                    self.us207.append("edge values")
                    self.advance()
                    values.append(self.expr())
                return "edge_item", {"node": "edge", "name": ename, "a": a, "b": b, "values": values}

            edges = [n for _, n, _ in self.block(edge_item, None, decls=("edge_item",))]
            return "edge", {"node": "edge_type", "name": name, "fields": fields, "edges": edges}
        return self.prop_key(), None

    def grid_item(self, doc, assume):
        if self.at_kw("cell"):
            self.advance()
            return "cell", self.ident()
        key = self.prop_key()
        if key in ("width", "height"):
            return key, self.arith()
        return key, None

    def zone_decl(self):
        self.expect_kw("zone")
        name = self.ident()
        per = None
        if self.at_kw("per"):
            self.advance()
            per = self.ident()

        def item(doc, assume):
            key = self.prop_key()
            if key == "visibility":
                return key, self.ident("`public`, `owner` or `hidden`")
            if key == "ordered":
                if not self.at_kw("true", "false"):
                    raise self.unexpected("`true` or `false`")
                return key, self.advance().text == "true"
            return key, None

        d = dict((k, n) for k, n, _ in self.block(item, "zone"))
        return {"node": "zone", "name": name, "per": per, "visibility": d["visibility"], "ordered": d.get("ordered", False)}

    def turn_item(self, doc, assume):
        if self.at_kw("step"):
            self.advance()
            name = self.ident()

            def item(doc, assume):
                key = self.prop_key()
                if key == "when":
                    self.us207.append("step when")
                    return key, self.expr()
                if key == "repeat":
                    self.us207.append("step repeat")
                    if not self.at_kw("true", "false"):
                        raise self.unexpected("`true` or `false`")
                    return key, self.advance().text == "true"
                if key == "otherwise":
                    self.us207.append("step otherwise")
                    return key, self.ident("an action")
                if key != "choose":
                    return key, None
                names = [self.ident()]
                while self.at_p(","):
                    self.advance()
                    names.append(self.ident())
                return key, names

            d = dict((k, n) for k, n, _ in self.block(item, "step"))
            return "step", {"node": "step", "name": name, "when": d.get("when"), "repeat": d.get("repeat", False),
                            "choose": d["choose"], "otherwise": d.get("otherwise")}
        key = self.prop_key()
        if key == "order":
            return key, self.ident()
        return key, None

    def action_decl(self):
        self.expect_kw("action")
        name = self.ident()
        params = []
        if self.at_p("("):
            if self.peek().kind == "PUNCT" and self.peek().text == ")":
                raise err("E1034", "empty parentheses after an action name", self.tok)
            params = self.fields()

        def item(doc, assume):
            if self.at_kw("require"):
                self.advance()

                def cond(doc, assume):
                    return "cond", self.expr()

                return "require", [n for _, n, _ in self.block(cond)]
            if self.at_kw("cost", "effect"):
                kw = self.advance().text
                return kw, self.stmt_block()
            return self.prop_key(), None

        d = dict((k, n) for k, n, _ in self.block(item, "action"))
        return {
            "node": "action", "name": name, "params": params,
            "require": d.get("require", []), "cost": d.get("cost"), "effect": d.get("effect"),
        }

    def procedure_decl(self):
        self.expect_kw("procedure")
        name = self.ident()
        params = []
        if self.at_p("("):
            if self.peek().kind == "PUNCT" and self.peek().text == ")":
                raise err("E1034", "empty parentheses after a procedure name", self.tok)
            params = self.fields()
        return {"node": "procedure", "name": name, "params": params, "body": self.stmt_block()}

    def trigger_decl(self):
        self.expect_kw("trigger")
        name = self.ident()
        per = None
        if self.at_kw("per"):
            self.advance()
            per = self.ident()

        def item(doc, assume):
            if self.at_kw("effect"):
                self.advance()
                return "effect", self.stmt_block()
            key = self.prop_key()
            if key == "on":
                event = self.ident("an event")
                zone = None
                if self.at_p("("):
                    self.advance()
                    zone = self.zone_ref()
                    self.expect_p(")")
                else:
                    self.us207.append("event without a zone")
                return key, {"event": event, "zone": zone}
            if key == "when":
                return key, self.expr()
            return key, None

        d = dict((k, n) for k, n, _ in self.block(item, "trigger"))
        return {"node": "trigger", "name": name, "per": per, "on": d["on"], "when": d.get("when"), "effect": d["effect"]}

    def condition_decl(self):
        self.expect_kw("condition")
        name = self.ident()
        per = None
        if self.at_kw("per"):
            self.advance()
            per = self.ident()

        def item(doc, assume):
            key = self.prop_key()
            if key == "when":
                return key, self.expr()
            if key == "outcome":
                kind = self.ident("an outcome")
                player = None
                if self.at_p("("):
                    self.advance()
                    player = self.expr()
                    self.expect_p(")")
                return key, {"kind": kind, "player": player}
            return key, None

        d = dict((k, n) for k, n, _ in self.block(item, "condition"))
        return {"node": "condition", "name": name, "per": per, "when": d["when"], "outcome": d["outcome"]}

    def scoring_item(self, doc, assume):
        if self.at_kw("final"):
            self.advance()
            return "final", self.stmt_block()
        key = self.prop_key()
        if key == "rank_by":
            names = [self.ident()]
            while self.at_p(","):
                self.advance()
                names.append(self.ident())
            return key, names
        return key, None

    def invariant_decl(self):
        self.expect_kw("invariant")
        name = self.ident()
        self.expect_p(":")
        return {"node": "invariant", "name": name, "expr": self.expr()}

    def goal_value(self):
        neg = False
        if self.at_p("-"):
            self.advance()
            neg = True
        t = self.tok
        if t.kind not in ("INT", "PERCENT", "PP"):
            raise self.unexpected("a number, a percentage or `pp`")
        self.advance()
        unit = {"INT": None, "PERCENT": "percent", "PP": "pp"}[t.kind]
        return {"value": -t.value if neg else t.value, "unit": unit}

    def goal_decl(self):
        self.expect_kw("goal")
        name = self.ident()
        self.expect_p(":")
        mname = self.ident("a metric")
        args = []
        if self.at_p("("):
            self.advance()
            while True:
                if self.at("IDENT"):
                    aname = self.advance().text
                    if self.at_p(":"):
                        self.advance()
                        if self.at("IDENT"):
                            args.append({"name": aname, "value": self.advance().text})
                        else:
                            args.append({"name": aname, "value": self.goal_value()})
                    else:
                        args.append({"name": None, "value": aname})
                else:
                    args.append({"name": None, "value": self.goal_value()})
                if self.at_p(","):
                    self.advance()
                    continue
                break
            self.expect_p(")")
        node = {"node": "goal", "name": name, "metric": {"name": mname, "args": args},
                "value": None, "min": None, "max": None}
        if self.at_kw("in"):
            self.advance()
            node["op"] = "in"
            node["min"] = self.goal_value()
            self.expect_kw("to")
            node["max"] = self.goal_value()
        elif self.at_p(*CMP_OPS):
            node["op"] = self.advance().text
            node["value"] = self.goal_value()
        else:
            raise self.unexpected("a comparison")
        return node

    # -- statements --------------------------------------------------------
    def stmt_block(self):
        def item(doc, assume):
            return "statement", self.statement()

        return [n for _, n, _ in self.block(item)]

    def zone_ref(self):
        name = self.ident("a zone")
        key = None
        if self.at_p("("):
            self.advance()
            key = self.expr()
            self.expect_p(")")
        return {"zone": name, "key": key}

    def amount(self):
        if self.at_kw("all"):
            self.advance()
            return "all"
        return self.arith()

    def bottom_of(self):
        if self.at_kw("bottom"):
            self.advance()
            self.expect_kw("of")
            return True
        return False

    def statement(self):
        t = self.tok
        if t.kind == "KW":
            w = t.text
            if w == "move":
                self.advance()
                amount = self.amount()
                if amount != "all" and self.at_kw("to"):
                    # Section 9.8: `move x to [bottom of] z`.
                    self.us207.append("move_one")
                    self.advance()
                    bottom = self.bottom_of()
                    return {"node": "move_one", "component": amount, "to": self.zone_ref(), "bottom": bottom}
                pattern = None
                if self.at("IDENT"):
                    # Section 8.6: `move N p from A to B`.
                    self.us207.append("move pattern")
                    pname = self.advance().text
                    pattern = self.call_rest(pname) if self.at_p("(") else {"node": "name", "name": pname}
                    if pattern["node"] == "comprehension":
                        raise self.unexpected("`from`")
                self.expect_kw("from")
                src = self.zone_ref()
                if self.at("IDENT"):
                    self.us207.append("move pattern")
                    raise err("E1039", "component pattern after the source zone", self.tok)
                self.expect_kw("to")
                bottom = self.bottom_of()
                dst = self.zone_ref()
                return {"node": "move", "amount": amount, "pattern": pattern, "from": src, "to": dst, "bottom": bottom}
            if w == "do":
                self.us207.append("do")
                self.advance()
                name = self.ident("a procedure")
                args = []
                if self.at_p("("):
                    if self.peek().kind == "PUNCT" and self.peek().text == ")":
                        raise err("E1034", "empty parentheses after a procedure name", self.tok)
                    self.advance()
                    args = [self.expr()]
                    while self.at_p(","):
                        self.advance()
                        if self.at_p(")"):
                            break
                        args.append(self.expr())
                    self.expect_p(")")
                return {"node": "do", "procedure": name, "args": args}
            if w == "deal":
                self.advance()
                amount = self.amount()
                self.expect_kw("from")
                src = self.zone_ref()
                self.expect_kw("to")
                return {"node": "deal", "amount": amount, "from": src, "to": self.ident("a zone")}
            if w == "shuffle":
                self.advance()
                return {"node": "shuffle", "zone": self.zone_ref()}
            if w == "let":
                self.advance()
                name = self.ident()
                self.expect_p("=")
                if self.at_kw("roll"):
                    self.advance()
                    lo = self.arith()
                    self.expect_kw("to")
                    hi = self.arith()
                    return {"node": "let_roll", "name": name, "min": lo, "max": hi}
                return {"node": "let", "name": name, "value": self.expr()}
            if w == "if":
                self.advance()
                branches = [{"cond": self.expr(), "body": self.stmt_block()}]
                els = None
                while self.at_kw("else"):
                    self.advance()
                    if self.at_kw("if"):
                        self.advance()
                        branches.append({"cond": self.expr(), "body": self.stmt_block()})
                        continue
                    els = {"body": self.stmt_block(), "end_comments": []}
                    break
                if self.tok.kind == "IDENT" and self.tok.text in ("elif", "elsif", "elseif"):
                    raise err("E1015", "write `else if`", self.tok)
                if self.at("NL"):
                    j = self.i
                    while self.t[j].kind == "NL":
                        j += 1
                    if self.t[j].kind == "KW" and self.t[j].text == "else":
                        raise err("E1015", "`else` must be on the same line as `}`", self.t[j])
                return {"node": "if", "branches": branches, "else": els}
            if w == "for":
                self.advance()
                var = self.ident()
                self.expect_kw("in")
                over = self.set_expr()
                return {"node": "for", "var": var, "over": over, "body": self.stmt_block()}
            if w == "else":
                raise err("E1015", "`else` must be on the same line as `}`", t)
            if w == "roll":
                raise err("E1033", "`roll` inside an expression", t)
            raise self.unexpected("a statement")
        if t.kind == "IDENT":
            if t.text in ("elif", "elsif", "elseif"):
                raise err("E1015", "write `else if`", t)
            name = self.advance().text
            key = None
            args = 0
            if self.at_p("("):
                self.advance()
                while not self.at_p(")"):
                    item = self.expr()
                    key = item if args == 0 else key
                    args += 1
                    if not self.at_p(","):
                        break
                    self.advance()
                self.expect_p(")")
            if not self.at_p("=", "+=", "-="):
                if name in LOOP_WORDS:
                    self.us207.append("loop word")
                    raise err("E1041", "`%s` does not exist: loops run over finite sets" % name, t)
                if self.at("NL") or self.at("EOF") or self.at_p("}"):
                    self.us207.append("bare statement")
                    raise err("E1040", "a statement that is only a name or a call", t)
                raise self.unexpected("`=`, `+=` or `-=`")
            if args > 1:
                raise err("E1010", "unexpected token (expected one key, found %d)" % args, t)
            if args == 0 and self.t[self.i - 1].text == ")":
                raise err("E1010", "unexpected token (expected a key, found `)`)", t)
            op = self.advance().text
            return {"node": "assign", "target": {"name": name, "key": key}, "op": op, "value": self.expr()}
        raise self.unexpected("a statement")

    # -- expressions -------------------------------------------------------
    def expr(self):
        first = self.tok
        operands = [self.not_expr()]
        ops = []
        while self.at_kw("and", "or"):
            ops.append(self.advance().text)
            operands.append(self.not_expr())
        if "and" in ops and "or" in ops:
            raise err("E1016", "`and` and `or` mixed without parentheses", first)
        node = operands[0]
        for op, rhs in zip(ops, operands[1:]):
            node = {"node": "binary", "op": op, "left": node, "right": rhs}
        if self.at_p("="):
            raise err("E1012", "`=` in a condition", self.tok)
        return node

    def not_expr(self):
        if self.at_kw("not"):
            self.advance()
            return {"node": "unary", "op": "not", "operand": self.not_expr()}
        return self.cmp_expr()

    def cmp_expr(self):
        left = self.arith()
        node = left
        if self.at_p(*CMP_OPS):
            op = self.advance().text
            node = {"node": "binary", "op": op, "left": left, "right": self.arith()}
        elif self.at_kw("in"):
            self.advance()
            lo = self.arith()
            self.expect_kw("to")
            hi = self.arith()
            node = {"node": "in_range", "value": left, "min": lo, "max": hi}
        else:
            if self.at_p("="):
                raise err("E1012", "`=` in a condition", self.tok)
            return node
        if self.at_p(*CMP_OPS) or self.at_kw("in"):
            raise err("E1017", "chained comparison", self.tok)
        if self.at_p("="):
            raise err("E1012", "`=` in a condition", self.tok)
        return node

    def set_expr(self):
        lo = self.arith()
        if self.at_kw("to"):
            self.advance()
            return {"node": "range", "min": lo, "max": self.arith()}
        return lo

    def arith(self):
        node = self.term()
        while self.at_p("+", "-"):
            op = self.advance().text
            node = {"node": "binary", "op": op, "left": node, "right": self.term()}
        return node

    def term(self):
        node = self.unary()
        while self.at_p("*", "/") or self.at_kw("mod"):
            op = self.advance().text
            node = {"node": "binary", "op": op, "left": node, "right": self.unary()}
        return node

    def unary(self):
        if self.at_p("-"):
            self.advance()
            return {"node": "unary", "op": "-", "operand": self.unary()}
        node = self.primary()
        while self.at_p("."):
            self.advance()
            node = {"node": "attr", "object": node, "attr": self.ident("a field")}
        return node

    def primary(self):
        t = self.tok
        if t.kind == "INT":
            self.advance()
            return {"node": "int", "value": t.value}
        if t.kind in ("PERCENT", "PP"):
            raise err("E1021", "percent or `pp` outside `goals`", t)
        if t.kind == "STRING":
            raise err("E1036", "text in an expression", t)
        if t.kind == "KW":
            if t.text in ("true", "false"):
                self.advance()
                return {"node": "bool", "value": t.text == "true"}
            if t.text == "players":
                self.advance()
                return {"node": "name", "name": "players"}
            if t.text == "all" and self.peek().kind == "PUNCT" and self.peek().text == "(":
                self.advance()
                return self.call_rest("all")
            if t.text == "roll":
                raise err("E1033", "`roll` inside an expression", t)
            raise err("E1018", "keyword `%s` used as a name" % t.text, t) if self.peek().kind == "PUNCT" and self.peek().text == "(" else self.unexpected("an expression")
        if t.kind == "IDENT":
            self.advance()
            if self.at_p("("):
                return self.call_rest(t.text)
            return {"node": "name", "name": t.text}
        if t.kind == "PUNCT" and t.text == "(":
            self.advance()
            inner = self.expr()
            self.expect_p(")")
            return {"node": "paren", "expr": inner}
        raise self.unexpected("an expression")

    def call_rest(self, callee):
        self.expect_p("(")
        if self.at_p(")"):
            self.advance()
            return {"node": "call", "callee": callee, "args": []}
        args = []
        while True:
            item = self.expr()
            if self.at_kw("for"):
                # Section 4.4: a comprehension is the last argument.
                self.advance()
                var = self.ident()
                self.expect_kw("in")
                over = self.set_expr()
                if args:
                    self.us207.append("comprehension arguments")
                filt = None
                if self.at_kw("if"):
                    self.us207.append("comprehension filter")
                    self.advance()
                    filt = self.expr()
                self.expect_p(")")
                return {"node": "comprehension", "callee": callee, "args": args, "body": item,
                        "var": var, "over": over, "filter": filt}
            args.append(item)
            if not self.at_p(","):
                break
            self.advance()
            if self.at_p(")"):
                break
        self.expect_p(")")
        return {"node": "call", "callee": callee, "args": args}


def parse(data):
    tokens, comments = lex(data)
    return Parser(tokens).parse_file()


def parse_with_lost_trivia(data):
    """Return (ast, [(property, line, assume list)]) for annotations that
    the AST of section 13 cannot hold."""
    tokens, comments = lex(data)
    p = Parser(tokens)
    return p.parse_file(), p.lost_trivia


def parse_tokens(tokens):
    return Parser(tokens).parse_file()


def parse_with_us207(data):
    """Return (ast or DslError, [US-207 constructs the parse entered])."""
    tokens, comments = lex(data)
    p = Parser(tokens)
    try:
        return p.parse_file(), p.us207
    except DslError as e:
        return e, p.us207


def trivia(assume, end=False):
    """A trivia object of section 13.1 (`//` comments are not tracked here)."""
    t = {"assume": assume, "comments": [], "trailing_comment": None, "blank_line_before": False}
    if end:
        t["end_comments"] = []
    return t


def strip_trivia(node, keys=("doc", "assume", "comments", "trailing_comment", "blank_line_before", "end_comments",
                             "property_trivia", "section_trivia", "span")):
    """Section 13.1 equality: drop spans; also drop trivia for comparing with
    abridged examples."""
    if isinstance(node, dict):
        return {k: strip_trivia(v, keys) for k, v in node.items() if k not in keys}
    if isinstance(node, list):
        return [strip_trivia(v, keys) for v in node]
    return node
