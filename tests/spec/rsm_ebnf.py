# US-101 D-5: reads the EBNF of docs/dsl-spec.md section 4 exactly as it is
# written in the spec, checks that it is closed (every rule used is defined,
# every rule defined is reachable) and recognises token streams of
# rsm_lexer.py with it. No interpretation: if the grammar text and the
# examples disagree, this module says so.

import re

TOKEN_CLASSES = {"IDENT", "INT", "STRING", "PERCENT", "PP", "NL", "DOC", "ANNOTATION", "EOF"}


class GrammarError(Exception):
    pass


def extract_ebnf_blocks(spec_text):
    """Return the bodies of the ```ebnf blocks of section 4."""
    sec4 = spec_text.split("\n## 4. Grammar", 1)[1].split("\n## 5. ", 1)[0]
    return re.findall(r"```ebnf\n(.*?)```", sec4, flags=re.S)


def _strip_comments(text):
    return re.sub(r"\(\*.*?\*\)", " ", text, flags=re.S)


_RULE_START = re.compile(r"^([a-z_][a-z0-9_]*)(\(([A-Z])\))?\s*::=", re.M)


def split_rules(blocks):
    """Return {name: (param or None, body text)} in definition order."""
    rules = {}
    for block in blocks:
        text = _strip_comments(block)
        starts = list(_RULE_START.finditer(text))
        for idx, m in enumerate(starts):
            end = starts[idx + 1].start() if idx + 1 < len(starts) else len(text)
            body = text[m.end() : end]
            name = m.group(1)
            if name in rules:
                raise GrammarError("rule `%s` is defined twice" % name)
            rules[name] = (m.group(3), body)
    return rules


_META_TOKEN = re.compile(r'\s*(?:("[^"]*")|([A-Za-z_][A-Za-z0-9_]*)(\()?|(\|)|(\?)|(\*)|(\+)|(\()|(\)))')


def _meta_tokens(body):
    pos = 0
    out = []
    body = body.rstrip()
    while pos < len(body):
        m = _META_TOKEN.match(body, pos)
        if not m or m.end() == pos:
            rest = body[pos:].strip()
            if not rest:
                break
            raise GrammarError("cannot read grammar text near %r" % body[pos : pos + 20])
        pos = m.end()
        if m.group(1):
            out.append(("term", m.group(1)[1:-1]))
        elif m.group(2):
            out.append(("name", m.group(2), bool(m.group(3))))
        elif m.group(4):
            out.append(("|",))
        elif m.group(5):
            out.append(("?",))
        elif m.group(6):
            out.append(("*",))
        elif m.group(7):
            out.append(("+",))
        elif m.group(8):
            out.append(("(",))
        elif m.group(9):
            out.append((")",))
    return out


class _MetaParser:
    def __init__(self, toks, param_rules):
        self.t = toks
        self.i = 0
        self.param_rules = param_rules

    def peek(self):
        return self.t[self.i] if self.i < len(self.t) else None

    def alt(self):
        seqs = [self.seq()]
        while self.peek() and self.peek()[0] == "|":
            self.i += 1
            seqs.append(self.seq())
        return ("alt", seqs) if len(seqs) > 1 else seqs[0]

    def seq(self):
        items = []
        while True:
            p = self.peek()
            if p is None or p[0] in ("|", ")"):
                break
            items.append(self.postfix())
        return ("seq", items)

    def postfix(self):
        node = self.atom()
        while self.peek() and self.peek()[0] in ("?", "*", "+"):
            op = self.peek()[0]
            self.i += 1
            node = ({"?": "opt", "*": "star", "+": "plus"}[op], node)
        return node

    def atom(self):
        p = self.peek()
        self.i += 1
        if p[0] == "term":
            return ("term", p[1])
        if p[0] == "(":
            node = self.alt()
            if not self.peek() or self.peek()[0] != ")":
                raise GrammarError("unbalanced parentheses in grammar")
            self.i += 1
            return node
        if p[0] == "name":
            name, call = p[1], p[2]
            if name in TOKEN_CLASSES:
                return ("class", name)
            if len(name) == 1 and name.isupper():
                return ("param", name)
            if name.isupper():
                raise GrammarError("unknown token class `%s`" % name)
            if call:
                if name not in self.param_rules:
                    raise GrammarError("`%s(...)` used but `%s` takes no parameter" % (name, name))
                arg = self.alt()
                if not self.peek() or self.peek()[0] != ")":
                    raise GrammarError("unbalanced call in grammar")
                self.i += 1
                return ("call", name, arg)
            return ("nt", name)
        raise GrammarError("unexpected %r in grammar" % (p,))


class Grammar:
    def __init__(self, spec_text):
        blocks = extract_ebnf_blocks(spec_text)
        if not blocks:
            raise GrammarError("no ```ebnf blocks in section 4")
        raw = split_rules(blocks)
        param_rules = {n for n, (p, _) in raw.items() if p}
        self.params = {n: p for n, (p, _) in raw.items()}
        self.rules = {}
        for name, (_, body) in raw.items():
            mp = _MetaParser(_meta_tokens(body), param_rules)
            node = mp.alt()
            if mp.i != len(mp.t):
                raise GrammarError("trailing grammar text in rule `%s`" % name)
            self.rules[name] = node

    # -- static checks ---------------------------------------------------
    def _walk(self, node, f):
        f(node)
        kind = node[0]
        if kind == "alt" or kind == "seq":
            for n in node[1]:
                self._walk(n, f)
        elif kind in ("opt", "star", "plus"):
            self._walk(node[1], f)
        elif kind == "call":
            self._walk(node[2], f)

    def references(self, name):
        out = set()

        def f(n):
            if n[0] == "nt":
                out.add(n[1])
            elif n[0] == "call":
                out.add(n[1])

        self._walk(self.rules[name], f)
        return out

    def terminals(self):
        out = set()
        for node in self.rules.values():
            self._walk(node, lambda n: out.add(n[1]) if n[0] == "term" else None)
        return out

    def classes(self):
        out = set()
        for node in self.rules.values():
            self._walk(node, lambda n: out.add(n[1]) if n[0] == "class" else None)
        return out

    def undefined(self):
        missing = set()
        for name in self.rules:
            for r in self.references(name):
                if r not in self.rules:
                    missing.add((name, r))
        return sorted(missing)

    def unreachable(self, start="file"):
        seen = set()
        todo = [start]
        while todo:
            n = todo.pop()
            if n in seen or n not in self.rules:
                continue
            seen.add(n)
            todo.extend(self.references(n))
        return sorted(set(self.rules) - seen)

    # -- recogniser ------------------------------------------------------
    def recognise(self, tokens, keywords, start="file"):
        """Return the set of end positions of `start` from position 0."""
        memo = {}
        active = set()

        def match_term(text, pos):
            if pos >= len(tokens):
                return False
            t = tokens[pos]
            if re.match(r"[a-z_]+$", text):
                if text in keywords:
                    return t.kind == "KW" and t.text == text
                return t.kind == "IDENT" and t.text == text
            return t.kind == "PUNCT" and t.text == text

        def ends(node, pos, env):
            kind = node[0]
            if kind == "term":
                return {pos + 1} if match_term(node[1], pos) else set()
            if kind == "class":
                if pos < len(tokens) and tokens[pos].kind == node[1]:
                    return {pos + 1}
                return set()
            if kind == "seq":
                cur = {pos}
                for item in node[1]:
                    nxt = set()
                    for p in cur:
                        nxt |= ends(item, p, env)
                    cur = nxt
                    if not cur:
                        break
                return cur
            if kind == "alt":
                out = set()
                for n in node[1]:
                    out |= ends(n, pos, env)
                return out
            if kind == "opt":
                return {pos} | ends(node[1], pos, env)
            if kind in ("star", "plus"):
                if kind == "plus":
                    frontier = set(ends(node[1], pos, env))
                else:
                    frontier = {pos}
                result = set(frontier)
                while frontier:
                    nxt = set()
                    for p in frontier:
                        nxt |= ends(node[1], p, env)
                    nxt -= result
                    result |= nxt
                    frontier = nxt
                return result
            if kind == "param":
                arg, arg_env = env[node[1]]
                return ends(arg, pos, arg_env)
            if kind == "nt":
                return rule(node[1], pos, None, env)
            if kind == "call":
                return rule(node[1], pos, node[2], env)
            raise GrammarError("bad node %r" % (kind,))

        def rule(name, pos, arg, caller_env):
            if name not in self.rules:
                raise GrammarError("undefined rule `%s`" % name)
            key = (name, pos, repr(arg) if arg is not None else None)
            if key in memo:
                return memo[key]
            if key in active:
                raise GrammarError("left recursion through `%s`" % name)
            active.add(key)
            env = {}
            if self.params.get(name):
                env[self.params[name]] = (arg, caller_env)
            result = ends(self.rules[name], pos, env)
            active.discard(key)
            memo[key] = frozenset(result)
            return memo[key]

        return rule(start, 0, None, {})

    def accepts(self, tokens, keywords, start="file"):
        return len(tokens) in self.recognise(tokens, keywords, start)
