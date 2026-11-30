#!/usr/bin/env python3
# US-102 D-5 D-9: exports the syntax corpus of the spec checker in tests/spec/
# as JSON, for the Rust parser tests (crates/rs-dsl/tests/spec_corpus.rs).
#
#   python3 -I crates/rs-dsl/tests/spec_corpus.py > crates/rs-dsl/tests/data/spec_corpus.json
#
# The output has three parts, all taken from tests/spec/ without changing it:
# - `cases`: every case of tests/spec/spec_cases.py (a whole file and the
#   diagnostic code the prose of docs/dsl-spec.md gives for it, or null);
# - `fragments`: every DSL code block of docs/dsl-spec.md, wrapped into a file
#   the way check_spec.py does it;
# - `python_ast`: for every valid input, and for the examples, the AST of
#   the independent Python parser (tests/spec/rsm_parser.py) with trivia and
#   spans removed by its own strip_trivia();
# - `us207`: the constructs of US-207 (sections 13.4, 18.1) that the
#   reference parse entered, for every input; rs-dsl reads them from US-208.
#
# The Rust tests read the committed copy, so they run without Python; a test
# with Python checks that the copy is up to date. Standard library only.

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
SPEC_TOOLS = os.path.join(ROOT, "tests", "spec")
sys.path.insert(0, SPEC_TOOLS)  # `python3 -I` does not add it
sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout

import check_spec  # noqa: E402
import spec_cases  # noqa: E402
from rsm_lexer import DslError  # noqa: E402
from rsm_parser import parse_with_us207, strip_trivia  # noqa: E402


def judged(data):
    """(stripped AST or None, US-207 constructs the reference parse entered).

    A non-empty list marks syntax of US-207 (sections 13.4 and 18.1), which
    rs-dsl reads only from US-208 on."""
    try:
        ast, used = parse_with_us207(data)
    except DslError as e:  # the lexer rejects it
        return None, []
    if isinstance(ast, DslError):
        return None, sorted(set(used))
    return strip_trivia(ast), sorted(set(used))


def cases():
    out = []
    for name, where, source, code, _ in spec_cases.CASES:
        entry = {"name": name, "section": where, "code": code}
        if isinstance(source, bytes):
            entry["source"] = None
            entry["source_hex"] = source.hex()
        else:
            entry["source"] = source
            entry["source_hex"] = None
        ast, used = judged(source)
        entry["python_ast"] = ast if code is None else None
        entry["us207"] = used
        out.append(entry)
    return out


def fragments():
    out = []
    for heading, lang, body, line in check_spec.code_blocks():
        if lang in ("ebnf", "json"):
            continue
        first = body.split("\n")[0].strip()
        key = next(
            (k for k in check_spec.MANIFEST if heading.startswith(k[0]) and k[1] == first),
            None,
        )
        kind = check_spec.MANIFEST.get(key)
        if kind in (None, "words", "pseudocode"):
            continue
        if kind == "annotation":
            # One `@assume` line: put it above a statement.
            text = "dsl 0\n\nsetup {\n  " + body.strip("\n") + "\n  shuffle deck\n}\n"
        elif kind == "cheat_sheet":
            text = check_spec.assemble_cheat_sheet(body)[0]
        else:
            text = check_spec.wrap(kind, body)
        ast, used = judged(text)
        out.append(
            {
                "line": line,
                "heading": heading.strip("# "),
                "kind": kind,
                "source": text,
                "python_ast": ast,
                "us207": used,
            }
        )
    return out


def examples():
    out = []
    for path in ("games/nim/nim.rsm", "games/war/war.rsm", "games/rail-sketch/rail_sketch.rsm"):
        with open(os.path.join(ROOT, *path.split("/")), "rb") as f:
            ast, used = judged(f.read())
        out.append({"path": path, "python_ast": ast, "us207": used})
    return out


def main():
    corpus = {
        "generated_by": "crates/rs-dsl/tests/spec_corpus.py",
        "cases": cases(),
        "fragments": fragments(),
        "examples": examples(),
    }
    sys.stdout.write(json.dumps(corpus, indent=1, ensure_ascii=True))
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
