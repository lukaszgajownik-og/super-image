# US-101 D-5 D-9: independent lexer for the Rulesmith DSL v0, written from
# docs/dsl-spec.md section 3 (files, header, newlines, comments, doc
# comments, annotations, identifiers, keywords, literals, punctuation) and the
# token classes of section 4.1. Standard library only; run with `python3 -I`.
# US-207 D-1 D-11: keywords, predeclared names, contextual values and
# property keys of the Ticket to Ride extensions.

import re

# Section 3.7. The checker compares this set with the list in the spec, so a
# change on either side is caught.
KEYWORDS = frozenset(
    """
    dsl game params players components board zones setup turn actions
    procedures triggers end scoring invariants goals
    param enum table token card faces counter graph node edge grid cell zone step action
    procedure trigger condition invariant goal per
    require cost effect final
    move deal shuffle let roll if else for in from to bottom of all do
    and or not mod true false int bool
    """.split()
)

PREDECLARED = frozenset(
    """
    player actor turns
    count top at next seat min max any sum
    neighbors adjacent parallel connected longest_trail
    """.split()
)

# Section 3.7 (US-207): identifiers with a meaning only as the value of one
# property. Not reserved and not predeclared.
CONTEXTUAL_VALUES = {
    "order": frozenset(["seats"]),
    "visibility": frozenset(["public", "owner", "hidden"]),
    "outcome": frozenset(["win", "lose", "draw", "by_score"]),
    "on": frozenset(["emptied", "turn_end"]),
}

PROPERTY_KEYS = frozenset(
    "title count copies start visibility ordered order when repeat choose "
    "otherwise on outcome rank_by width height".split()
)

# Section 3.9, longest match first.
PUNCT2 = ["+=", "-=", "==", "!=", "<=", ">="]
PUNCT1 = list("{}(),:.=<>+-*/@")

MAX_LITERAL = 2**53 - 1
MAX_IDENT = 64


class DslError(Exception):
    def __init__(self, code, message, line=0, column=0):
        super().__init__("%s %s at %d:%d" % (code, message, line, column))
        self.code = code
        self.message = message
        self.line = line
        self.column = column


class Token:
    __slots__ = ("kind", "text", "value", "line", "col")

    def __init__(self, kind, text, value, line, col):
        self.kind = kind  # IDENT KW INT STRING PERCENT PP NL DOC ANNOTATION PUNCT EOF
        self.text = text
        self.value = value
        self.line = line
        self.col = col

    def __repr__(self):
        return "%s(%r)@%d:%d" % (self.kind, self.text, self.line, self.col)


def decode(data):
    """Section 3.1: UTF-8, optional BOM, CRLF read as LF."""
    if isinstance(data, str):
        text = data
    else:
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError as e:
            raise DslError("E1003", "invalid UTF-8", 1, e.start + 1)
    if text.startswith("﻿"):
        text = text[1:]
    return text.replace("\r\n", "\n")


_IDENT_CHAR = re.compile(r"[A-Za-z0-9_]")


def _is_word_char(c):
    return bool(_IDENT_CHAR.match(c)) or (ord(c) > 127 and c.isalpha())


def _is_doc_line(stripped):
    # Section 3.4: exactly three slashes, then a non-slash or end of line.
    return stripped.startswith("///") and not stripped.startswith("////")


def check_header(text):
    """Section 3.2. Returns nothing; raises E1001 / E1002 / E1031 / E1035."""
    for number, line in enumerate(text.split("\n"), start=1):
        stripped = line.strip(" \t")
        if stripped == "":
            continue
        if _is_doc_line(stripped):
            raise DslError("E1031", "doc comment before the header", number, 1)
        if stripped.startswith("//"):
            continue
        code_part = stripped
        idx = code_part.find("//")
        if idx >= 0:
            code_part = code_part[:idx]
        code_part = code_part.rstrip(" \t")
        m = re.match(r"dsl(?:[ \t]+(.*))?$", code_part)
        if not m or m.group(1) is None or m.group(1).strip() == "":
            raise DslError("E1002", "missing DSL version header", number, 1)
        rest = m.group(1).strip(" \t")
        value = re.split(r"[ \t]+", rest, maxsplit=1)[0]
        if value != "0":
            col = line.index(value) + 1
            raise DslError("E1001", "unsupported DSL version", number, col)
        if rest != value:
            # Only a `//` comment may follow `dsl 0` (section 3.2).
            col = line.index(rest[len(value):].lstrip(" \t"), line.index(value) + 1) + 1
            raise DslError("E1035", "code after `dsl 0`", number, col)
        return
    raise DslError("E1002", "missing DSL version header", 1, 1)


def _lex_string(line_text, start, number):
    """Section 3.8: one-line string with escapes \\" \\\\ \\n."""
    i = start + 1
    out = []
    while True:
        if i >= len(line_text):
            raise DslError("E1004", "unterminated string", number, start + 1)
        c = line_text[i]
        if c == '"':
            return "".join(out), i + 1
        if c == "\\":
            if i + 1 >= len(line_text):
                raise DslError("E1004", "unterminated string", number, start + 1)
            e = line_text[i + 1]
            if e == '"':
                out.append('"')
            elif e == "\\":
                out.append("\\")
            elif e == "n":
                out.append("\n")
            else:
                raise DslError("E1005", "invalid escape in a string", number, i + 1)
            i += 2
            continue
        out.append(c)
        i += 1


_ANNOT = re.compile(r'@assume A([1-9][0-9]*) (".*)$')


def _lex_annotation(stripped, number, col):
    """Section 3.5."""
    m = re.match(r"@([A-Za-z0-9_]*)", stripped)
    name = m.group(1) if m else ""
    if name == "":
        # An `@` that no name follows is a malformed annotation (section 3.5).
        raise DslError("E1029", "malformed annotation", number, col)
    if name != "assume":
        raise DslError("E1030", "unknown annotation", number, col)
    m = _ANNOT.match(stripped)
    if not m:
        raise DslError("E1029", "malformed `@assume`", number, col)
    ident = "A" + m.group(1)
    rest = m.group(2)
    text, end = _lex_string(rest, 0, number)
    if end != len(rest):
        raise DslError("E1029", "malformed `@assume`", number, col)
    return ident, text


def lex(data):
    """Return (tokens, comments). Raises DslError on the first error."""
    text = decode(data)
    check_header(text)
    tokens = []
    comments = []  # (line, text, trailing)
    depth = 0  # parentheses

    def last_significant():
        return tokens[-1] if tokens else None

    lines = text.split("\n")
    for number, line in enumerate(lines, start=1):
        is_last = number == len(lines)
        stripped = line.lstrip(" \t")
        indent = len(line) - len(stripped)
        had_code = False
        if _is_doc_line(stripped):
            body = stripped[3:]
            if body.startswith(" "):
                body = body[1:]
            # Sections 3.1 and 13.1: a final `\r` is not part of the text.
            body = body.rstrip("\r")
            tokens.append(Token("DOC", stripped, body, number, indent + 1))
            had_code = True
            i = len(line)
        elif stripped.startswith("@"):
            ident, atext = _lex_annotation(stripped.rstrip(" \t"), number, indent + 1)
            tokens.append(Token("ANNOTATION", stripped, (ident, atext), number, indent + 1))
            had_code = True
            i = len(line)
        else:
            i = 0
        while i < len(line):
            c = line[i]
            col = i + 1
            if c in " \t":
                i += 1
                continue
            if _is_doc_line(line[i:]):
                # Section 3.4: `///` after code is not a doc comment.
                raise DslError("E1031", "doc comment after code", number, col)
            if line.startswith("//", i):
                comments.append((number, line[i + 2 :].rstrip("\r"), had_code))
                break
            if line.startswith("/*", i):
                raise DslError("E1032", "block comments are not supported", number, col)
            had_code = True
            if line.startswith("..", i):
                raise DslError("E1020", "`..` is not a range", number, col)
            if c.isdigit() and c.isascii():
                j = i
                while j < len(line) and (line[j].isdigit() and line[j].isascii() or line[j] == "_"):
                    j += 1
                digits = line[i:j]
                # `..` is checked before fractions (section 3.8).
                if line.startswith("..", j):
                    raise DslError("E1020", "`..` is not a range", number, j + 1)
                if j < len(line) and line[j] == "." and j + 1 < len(line) and line[j + 1].isdigit():
                    raise DslError("E1008", "fractions are not supported", number, col)
                kind = "INT"
                if j < len(line) and line[j] in "eE" and re.match(r"[eE][+-]?[0-9]", line[j:]):
                    raise DslError("E1008", "fractions are not supported", number, col)
                if j < len(line) and line[j] == "%":
                    kind = "PERCENT"
                    end = j + 1
                elif line.startswith("pp", j) and not (j + 2 < len(line) and _is_word_char(line[j + 2])):
                    kind = "PP"
                    end = j + 2
                elif j < len(line) and _is_word_char(line[j]):
                    raise DslError("E1006", "invalid integer literal", number, col)
                else:
                    end = j
                if (
                    digits.startswith("_")
                    or digits.endswith("_")
                    or "__" in digits
                    or (len(digits.replace("_", "")) > 1 and digits[0] == "0")
                ):
                    raise DslError("E1006", "invalid integer literal", number, col)
                value = int(digits.replace("_", ""))
                if value > MAX_LITERAL:
                    raise DslError("E1007", "integer literal too large", number, col)
                tokens.append(Token(kind, line[i:end], value, number, col))
                i = end
                continue
            if _is_word_char(c):
                j = i
                while j < len(line) and _is_word_char(line[j]):
                    j += 1
                word = line[i:j]
                if any(ord(ch) > 127 for ch in word):
                    raise DslError("E1019", "non-ASCII character in a name", number, col)
                if word[0] == "_" or any(ch.isupper() for ch in word):
                    raise DslError("E1009", "uppercase letter or leading `_` in a name", number, col)
                if len(word) > MAX_IDENT:
                    raise DslError("E1037", "name longer than 64 characters", number, col)
                kind = "KW" if word in KEYWORDS else "IDENT"
                tokens.append(Token(kind, word, word, number, col))
                i = j
                continue
            if c == '"':
                value, end = _lex_string(line, i, number)
                tokens.append(Token("STRING", line[i:end], value, number, col))
                i = end
                continue
            if line.startswith("&&", i) or line.startswith("||", i):
                raise DslError("E1013", "`&&`, `||` or `!`", number, col)
            if c == "!" and not line.startswith("!=", i):
                raise DslError("E1013", "`&&`, `||` or `!`", number, col)
            if c == "%":
                raise DslError("E1021", "`%` as remainder", number, col)
            if c == ";":
                raise DslError("E1014", "`;` is not used", number, col)
            two = line[i : i + 2]
            if two in PUNCT2:
                tokens.append(Token("PUNCT", two, two, number, col))
                i += 2
                continue
            if c in PUNCT1:
                if c == "(":
                    depth += 1
                elif c == ")":
                    depth = max(0, depth - 1)
                tokens.append(Token("PUNCT", c, c, number, col))
                i += 1
                continue
            raise DslError("E1003", "unexpected character", number, col)
        # End of line (section 3.3).
        if is_last:
            break
        if depth > 0:
            continue
        prev = last_significant()
        if prev is not None and prev.kind == "PUNCT" and prev.text == ",":
            continue
        tokens.append(Token("NL", "\n", None, number, len(line) + 1))
    tokens.append(Token("EOF", "", None, len(lines), 1))
    return tokens, comments
