#!/usr/bin/env python3
# US-102 D-5 D-9 (tester): mutations of the Nim and War examples for the
# differential test in us102_mutations.rs.
#
# Each mutation is one splice of the original file (byte offsets): a token
# deleted, duplicated, swapped with its neighbour, or replaced by another
# token of the DSL vocabulary. The independent parser of tests/spec/
# (written for US-101 from the spec only) decides whether the mutated file
# parses and, if not, the code and line of the first error. The result is
# written to tests/data/us102_mutations.json, which the Rust test replays
# against rs_dsl::parse_bytes. For accepted files it also keeps a hash of
# the AST without spans and `//` comment trivia (the Python parser does not
# track `//` comments), in canonical JSON: sorted keys, no spaces.
#
# Regenerate (deterministic, standard library only):
#   python3 -I crates/rs-dsl/tests/us102_mutations.py

import json
import os
import random
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, os.path.join(ROOT, "tests", "spec"))
sys.dont_write_bytecode = True

from rsm_lexer import DslError  # noqa: E402
from rsm_parser import parse_with_us207  # noqa: E402

GAMES = {
    "nim": os.path.join(ROOT, "games", "nim", "nim.rsm"),
    "war": os.path.join(ROOT, "games", "war", "war.rsm"),
}
OUT = os.path.join(HERE, "data", "us102_mutations.json")

# A rough tokenizer of the example files, only to find splice points. It is
# not the DSL lexer: what the mutated file means is decided by the parsers.
TOKEN = re.compile(
    rb'///?[^\n]*|"(?:[^"\\\n]|\\.)*"|[A-Za-z_][A-Za-z0-9_]*|[0-9][0-9_]*%?'
    rb'|==|!=|<=|>=|\+=|-=|[{}(),:.=<>+\-*/@%]|\n'
)

VOCABULARY = [
    b"{", b"}", b"(", b")", b",", b":", b".", b"=", b"==", b"+=", b"-=", b"<",
    b"+", b"-", b"*", b"/", b"\n", b"0", b"1", b"10_000", b"x", b"to", b"in",
    b"and", b"or", b"not", b"mod", b"all", b"per", b"let", b"move", b"if",
    b"else", b"for", b"from", b"player", b"zone", b"action", b"true",
    b'"s"', b"55%", b"3pp", b"@assume A9 \"t\"", b"/// d", b"// c", b";",
    b"&&", b"..", b"0.5", b"010", b"Foo", b"roll", b"{}",
]

TRIVIA_KEYS = ("comments", "trailing_comment", "end_comments", "blank_line_before", "span")
MAPS = ("property_trivia", "section_trivia")


def normalise(node):
    """Drop spans and the trivia the Python parser does not track (`//`
    comments and blank lines), then the trivia map entries left empty.

    The Python parser was written for US-101, before US-102 settled some
    details of section 13: it writes `doc: null` on statements and
    `doc`/`assume` on property expressions, no `assume` on `require`
    conditions, no `null` goal bounds and `else` as a bare list. So keys
    whose value is `null` or `[]` are dropped as well (they carry no
    content) and a bare `else` list becomes `{"body": [...]}`."""
    if isinstance(node, dict):
        out = {}
        for k, v in node.items():
            if k in TRIVIA_KEYS or v is None or v == []:
                continue
            if k == "repeat" and v is False:
                # Section 13.4 (US-207): the empty value of a new field, which
                # rs-dsl has from US-208 on; `null` and `[]` ones go above.
                continue
            if k == "else" and isinstance(v, list):
                # US-102 moved `end_comments` of `else` into an object
                # `{"body", "end_comments"}`; the Python parser keeps the list.
                v = {"body": v}
            v = normalise(v)
            if k in MAPS and isinstance(v, dict):
                v = {mk: mv for mk, mv in v.items()
                     if not all(x in ([], None, False, {}) for x in mv.values())}
            out[k] = v
        return out
    if isinstance(node, list):
        return [normalise(v) for v in node]
    return node


def fnv1a64(data):
    """FNV-1a, 64 bit, of the canonical JSON (sorted keys, no spaces)."""
    h = 0xCBF29CE484222325
    for b in data:
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def outcome(data):
    """The verdict of the reference parser, and `us207`: the constructs of
    US-207 (sections 13.4, 18.1) the parse entered. rs-dsl reads them from
    US-208 on, so the Rust test requires only that it rejects those files."""
    try:
        ast, used = parse_with_us207(data)
    except DslError as e:  # the lexer rejects it
        return {"ok": False, "code": e.code, "line": e.line, "us207": []}
    except RecursionError:
        return None
    except Exception:  # a bug in the reference tool, not a verdict
        return None
    used = sorted(set(used))
    if isinstance(ast, DslError):
        return {"ok": False, "code": ast.code, "line": ast.line, "us207": used}
    stripped = normalise(ast)
    canonical = json.dumps(stripped, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return {"ok": True, "ast_fnv1a64": "%016x" % fnv1a64(canonical.encode("utf-8")), "us207": used}


def mutations(data, rng):
    toks = [(m.start(), m.end()) for m in TOKEN.finditer(data)]
    out = []
    for i, (s, e) in enumerate(toks):
        text = data[s:e]
        out.append(("delete", s, e, b""))
        sep = b"" if text == b"\n" else b" "
        out.append(("duplicate", s, e, text + sep + text))
        if i + 1 < len(toks):
            s2, e2 = toks[i + 1]
            out.append(("swap", s, e2, data[s2:e2] + data[e:s2] + text))
        repl = rng.choice(VOCABULARY)
        if repl != text:
            out.append(("replace", s, e, repl))
    return out


def main():
    rng = random.Random(102)
    cases = []
    skipped = 0
    for game, path in sorted(GAMES.items()):
        with open(path, "rb") as f:
            data = f.read()
        for op, s, e, repl in mutations(data, rng):
            mutated = data[:s] + repl + data[e:]
            res = outcome(mutated)
            if res is None:
                skipped += 1
                continue
            case = {"game": game, "op": op, "start": s, "end": e,
                    "replacement": repl.decode("utf-8")}
            case.update(res)
            cases.append(case)
    doc = {
        "about": "US-102 tester: mutations of games/*.rsm judged by tests/spec/rsm_parser.py. "
                 "Regenerate with python3 -I crates/rs-dsl/tests/us102_mutations.py",
        "skipped_reference_crashes": skipped,
        "cases": cases,
    }
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(doc, f, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
        f.write("\n")
    ok = sum(1 for c in cases if c["ok"])
    print("%d mutations (%d accepted, %d rejected), %d skipped" % (len(cases), ok, len(cases) - ok, skipped))


if __name__ == "__main__":
    main()
