# US-101 D-5 D-7 D-9: syntax cases taken from the prose of docs/dsl-spec.md.
# Each case is a whole file, the diagnostic code the spec gives for it (or
# None when the spec says it is valid), where the spec says so, and whether
# the EBNF of section 4 as written should accept the token stream
# (True / False), or None when the lexer already rejects it.

BASE = """dsl 0

game g {
  title: "G"
}

players {
  count: 2
}

components {
  enum colour { red, blue }
  token stone {
    copies: 3
    start: supply
  }
  counter score per player: int 0 to 100 = 0
}

zones {
  zone supply { visibility: public }
  zone deck {
    visibility: hidden
    ordered: true
  }
}

turn {
  order: seats
  step main { choose: act }
}

actions {
  action act {
    require { @REQ@ }
    effect {
      @STMT@
    }
  }
}

end {
  condition c {
    when: @WHEN@
    outcome: draw
  }
}
@TAIL@"""


def base(req="true", stmt="score(actor) += 1", when="turns >= 3", tail=""):
    return (
        BASE.replace("@REQ@", req)
        .replace("@STMT@", stmt)
        .replace("@WHEN@", when)
        .replace("@TAIL@", tail)
    )


def swap(old, new, text=None):
    text = base() if text is None else text
    if old not in text:
        raise KeyError(old)
    return text.replace(old, new, 1)


GOALS = "\ngoals {\n  goal g1: win_rate(seat: 1) <= 55%\n}\n"

# US-207: fragments for the cases of the Ticket to Ride extensions.
TABLE = "  table bonus(won: bool): int 0 to 5 {\n    false: 0\n    true: 5\n  }\n"
FACES = ("  card chip(c: colour, n: int 1 to 3) {\n    start: supply\n    faces {\n      red, 1\n"
         "      blue, 3\n    }\n  }\n")
BOARD = ("\nboard {\n  graph map {\n    node city { north, south }\n\n"
         "    edge road(length: int 1 to 6) { north_south: north, south, 2 }\n  }\n}\n")
STEP = "step main {\n    when: turns >= 0\n    repeat: true\n    choose: act\n    otherwise: act\n  }"
PROCEDURES = ("\nprocedures {\n  procedure refill(p: player) {\n    move 1 from deck to supply\n  }\n\n"
              "  procedure tidy {\n    shuffle deck\n  }\n}\n")

# (name, section of the spec, source, expected code, EBNF accepts)
CASES = [
    # -- valid files ---------------------------------------------------------
    ("base file", "4", base(), None, True),
    ("header after comment lines", "3.2", "// c\n\n// d\n" + base(), None, True),
    ("header with trailing comment", "3.2", swap("dsl 0\n", "dsl 0  // version\n"), None, True),
    ("BOM is ignored", "3.1", "﻿" + base(), None, True),
    ("CRLF is read as LF", "3.1", base().replace("\n", "\r\n"), None, True),
    ("goal with percent", "3.8", base(tail=GOALS), None, True),
    ("goal in A to B and pp", "4.5", base(tail="\ngoals {\n  goal g1: median(turns) in 3 to 12\n  goal g2: skill_share <= 2pp\n}\n"), None, True),
    ("integer with underscores", "3.8", base(when="turns >= 10_000"), None, True),
    ("largest literal 2^53-1", "3.8", base(when="turns >= 9_007_199_254_740_991"), None, True),
    ("a and b and c", "4.4", base(when="true and true and true"), None, True),
    ("a or b or c", "4.4", base(when="true or true or false"), None, True),
    ("parenthesised mix of and/or", "4.4", base(when="(true and false) or true"), None, True),
    ("not binds tighter than and", "4.4", base(when="not true and false"), None, True),
    ("in range", "8.3", base(when="turns in 1 to 3"), None, True),
    ("x mod -1", "8.2", base(stmt="score(actor) = 7 mod -1"), None, True),
    ("floor division of negatives", "8.2", base(stmt="score(actor) = -7 / 2"), None, True),
    ("short-circuit example", "8.1", base(req="count(deck) > 0 and top(deck).rank > 3"), None, True),
    ("move to bottom of the same zone", "9.1", base(stmt="move 1 from deck to bottom of deck"), None, True),
    ("move all", "9.1", base(stmt="move all from supply to deck"), None, True),
    ("deal", "9.2", base(stmt="deal 2 from deck to hand"), None, True),
    ("let roll", "9.4", base(stmt="let die = roll 1 to 6"), None, True),
    ("for over a large range", "10.8", base(stmt="for i in 1 to 1_000_000_000 {\n        score(actor) += 0\n      }"), None, True),
    ("if / else if / else", "9.6", base(stmt="if true {\n        shuffle deck\n      } else if false {\n        shuffle deck\n      } else {\n        shuffle deck\n      }"), None, True),
    ("comprehensions", "8.5", base(when="all(count(deck) == 0 for p in players) or any(seat(p) == 1 for p in players) or sum(seat(p) for p in players) > 2"), None, True),
    ("start with a constant key", "7.4", swap("start: supply", "start: heap(left)"), None, True),
    ("multi-line enum with trailing comma", "3.10", swap("enum colour { red, blue }", "enum colour {\n    red,\n    blue,\n  }"), None, True),
    ("multi-line choose broken after commas", "3.10", swap("step main { choose: act }", "step main {\n    choose: act,\n      act2\n  }"), None, True),
    ("multi-line action parameters", "3.10", swap("action act {", "action act(\n    a: int 1 to 3,\n    b: colour,\n  ) {"), None, True),
    ("expression broken inside parentheses", "3.3", base(when="(turns >= 3\n      and true)"), None, True),
    ("four slashes are a comment", "3.4", swap("game g {", "//// not a doc\ngame g {"), None, True),
    ("comment after code", "3.4", swap("count: 2", "count: 2  // two"), None, True),
    ("comment ending with a carriage return", "3.1", swap("count: 2", "count: 2  // two\r"), None, True),
    ("annotation above a statement", "3.5", base(stmt='@assume A1 "Why."\n      score(actor) += 1'), None, True),
    ("doc and annotation above a declaration", "3.5", swap("  action act {", '  /// Act.\n  @assume A2 "Why."\n  action act {'), None, True),
    ("trigger per player", "7.10", base(tail="\n".join([""])).replace("\nend {", "\ntriggers {\n  trigger t per player {\n    on: emptied(hand(player))\n    effect {\n      shuffle deck\n    }\n  }\n}\n\nend {"), None, True),
    ("scoring", "7.12", base(tail="\nscoring {\n  final {\n    for p in players {\n      score(p) += count(hand(p)) / 2\n    }\n  }\n  rank_by: score, gems\n}\n"), None, True),
    ("board", "7.5", swap("\nzones {", "\nboard {\n  graph map {\n    node city { north, south }\n    edge road { north_south: north, south }\n  }\n  grid field {\n    cell square\n    width: 8\n    height: 8\n  }\n}\n\nzones {"), None, True),
    ("params", "7.2", swap("\nplayers {", "\nparams {\n  param max_take: int 1 to 20 = 3\n  param lo: int -5 to -1 = -2\n  param open_hands: bool = false\n}\n\nplayers {"), None, True),
    ("empty section", "5.1", base(tail="\ninvariants {\n}\n"), None, True),
    # Not stated by the spec: the grammar has no empty one-line block, so
    # `invariants {}` is a syntax error although 5.1 allows empty sections.
    ("empty one-line section", "4.1", base(tail="\ninvariants {}\n"), "E1010", False),
    # -- version header (3.2) ------------------------------------------------
    ("dsl 1", "3.2", swap("dsl 0", "dsl 1"), "E1001", None),
    ("dsl 01", "3.2", swap("dsl 0", "dsl 01"), "E1001", None),
    ("dsl 0.1", "3.2", swap("dsl 0", "dsl 0.1"), "E1001", None),
    ("dsl x", "3.2", swap("dsl 0", "dsl x"), "E1001", None),
    ("no header", "3.2", base().replace("dsl 0\n", "", 1), "E1002", None),
    ("empty file", "3.2", "", "E1002", None),
    ("dsl without a value", "3.2", swap("dsl 0", "dsl"), "E1002", None),
    ("doc comment before the header", "3.2", "/// doc\n" + base(), "E1031", None),
    ("doc comment after code", "3.4", swap("count: 2", "count: 2  /// two"), "E1031", None),
    ("doc comment after a comma in a list", "3.4", swap("enum colour { red, blue }", "enum colour { red, /// x\n    blue }"), "E1031", None),
    ("doc comment after a closing brace", "3.4", swap("  count: 2\n}", "  count: 2\n}  /// done"), "E1031", None),
    ("invalid UTF-8", "3.1", b"dsl 0\n// \xff\xfe\n", "E1003", None),
    # -- literals (3.8) ------------------------------------------------------
    ("leading zero", "3.8", base(when="turns >= 010"), "E1006", None),
    ("digits followed by letters", "3.8", base(when="turns >= 3abc"), "E1006", None),
    ("underscore at the end", "3.8", base(when="turns >= 1_"), "E1006", None),
    ("double underscore", "3.8", base(when="turns >= 1__0"), "E1006", None),
    ("literal above 2^53-1", "3.8", base(when="turns >= 9_007_199_254_740_992"), "E1007", None),
    ("fraction 0.5", "3.8", base(when="turns >= 0.5"), "E1008", None),
    ("fraction 1e3", "3.8", base(when="turns >= 1e3"), "E1008", None),
    ("fraction 1.5", "3.8", base(when="turns >= 1.5"), "E1008", None),
    ("range 1..20", "3.8", base(when="turns >= 1..20"), "E1020", None),
    ("range ..=", "3.8", base(when="turns in 1 ..= 20"), "E1020", None),
    ("invalid escape", "3.8", swap('title: "G"', 'title: "a\\tb"'), "E1005", None),
    ("unterminated string", "3.8", swap('title: "G"', 'title: "G'), "E1004", None),
    ("string in an expression", "3.8", base(when='turns == "three"'), "E1036", False),
    ("percent outside goals", "3.8", base(when="turns >= 55%"), "E1021", False),
    ("pp outside goals", "3.8", base(when="turns >= 3pp"), "E1021", False),
    ("% as remainder", "3.9", base(when="turns % 2 == 0"), "E1021", None),
    # -- names (3.6, 3.7) ------------------------------------------------------
    ("uppercase in a name", "3.6", swap("zone deck {", "zone trainCard {"), "E1009", None),
    ("leading underscore", "3.6", swap("zone deck {", "zone _deck {"), "E1009", None),
    ("non-ASCII name", "3.6", swap("zone deck {", "zone ręka {"), "E1019", None),
    ("keyword as a name", "3.7", swap("zone deck {", "zone end {"), "E1018", False),
    # -- operators (3.9) -------------------------------------------------------
    ("= in a condition", "3.9", base(when="turns = 3"), "E1012", False),
    ("= in require", "3.9", base(req="turns = 3"), "E1012", False),
    ("&&", "3.9", base(when="true && false"), "E1013", None),
    ("||", "3.9", base(when="true || false"), "E1013", None),
    ("! alone", "3.9", base(when="!true"), "E1013", None),
    # -- newlines, blocks (3.3) ------------------------------------------------
    ("semicolon", "3.3", base(stmt="score(actor) += 1;"), "E1014", None),
    ("{ on the next line", "3.3", swap("game g {", "game g\n{"), "E1011", False),
    ("else on a new line", "3.3", base(stmt="if true {\n        shuffle deck\n      }\n      else {\n        shuffle deck\n      }"), "E1015", False),
    ("elif", "4.3", base(stmt="if true {\n        shuffle deck\n      } elif false {\n        shuffle deck\n      }"), "E1015", False),
    ("two items on one line", "3.3", base(stmt="shuffle deck shuffle deck"), "E1035", False),
    # US-102 rulings on the first error (sections 3.2, 3.3, 3.5, 5.2).
    ("`}` where a line must end", "3.3", swap("  count: 2\n}\n", "  count: 2\n} }\n"), "E1010", False),
    ("second item in a one-line block", "3.3", swap("zone supply { visibility: public }", "zone supply { visibility: public public }"), "E1035", False),
    ("known property without `:`", "5.2", swap('title: "G"', 'title "G"'), "E1010", False),
    ("code after dsl 0", "3.2", swap("dsl 0", "dsl 0 0"), "E1035", None),
    # -- comments (3.4, 3.5) ---------------------------------------------------
    ("block comment", "3.4", swap("game g {", "/* c */\ngame g {"), "E1032", None),
    ("doc above a statement", "3.4", base(stmt="/// Doc.\n      score(actor) += 1"), "E1031", True),
    ("doc above a property", "3.4", swap('  title: "G"', '  /// Doc.\n  title: "G"'), "E1031", True),
    ("doc above require", "3.4", swap("    require {", "    /// Doc.\n    require {"), "E1031", True),
    ("doc above a section other than game", "3.4", swap("\nplayers {", "\n/// Doc.\nplayers {"), "E1031", True),
    ("@assume with lowercase id", "3.5", base(stmt='@assume a1 "x"\n      score(actor) += 1'), "E1029", None),
    ("@assume with leading zero", "3.5", base(stmt='@assume A01 "x"\n      score(actor) += 1'), "E1029", None),
    ("@assume A0", "3.5", base(stmt='@assume A0 "x"\n      score(actor) += 1'), "E1029", None),
    ("@assume without a string", "3.5", base(stmt="@assume A1 x\n      score(actor) += 1"), "E1029", None),
    ("@assume with two strings", "3.5", base(stmt='@assume A1 "x" "y"\n      score(actor) += 1'), "E1029", None),
    ("unknown annotation", "3.5", base(stmt='@note A1 "x"\n      score(actor) += 1'), "E1030", None),
    ("@ without a name", "3.5", base(stmt='@ A1 "x"\n      score(actor) += 1'), "E1029", None),
    # -- expressions (4.4) -----------------------------------------------------
    ("and/or mixed", "4.4", base(when="true and false or true"), "E1016", True),
    ("or/and mixed", "4.4", base(when="true or false and true"), "E1016", True),
    ("chained comparison", "4.4", base(when="1 < turns < 3"), "E1017", False),
    ("chained equality", "4.4", base(when="1 == turns == 3"), "E1017", False),
    ("roll in an expression", "4.3", base(stmt="let x = 1 + roll 1 to 6"), "E1033", False),
    ("roll in a condition", "4.3", base(when="roll 1 to 6 > 3"), "E1033", False),
    # -- program structure (5.1, 5.2) ------------------------------------------
    ("section out of order", "5.1", base().replace("\nplayers {\n  count: 2\n}\n", "\n").replace("\ngame g {", "\nplayers {\n  count: 2\n}\n\ngame g {"), "E1022", True),
    ("duplicate section", "5.1", swap("\ncomponents {", "\nplayers {\n  count: 3\n}\n\ncomponents {"), "E1023", True),
    ("unknown section", "5.1", base(tail="\nrules {\n  x: 1\n}\n"), "E1024", False),
    ("duplicate property", "5.2", swap('  title: "G"', '  title: "G"\n  title: "H"'), "E1025", True),
    ("unknown property", "5.2", swap("zone supply { visibility: public }", "zone supply { colour: public }"), "E1026", False),
    ("missing visibility", "5.2", swap("zone supply { visibility: public }", "zone supply { ordered: true }"), "E1027", True),
    ("cost before require", "5.2", swap("    require { true }\n", "    cost {\n      score(actor) -= 1\n    }\n    require { true }\n"), "E1028", True),
    ("empty parentheses after an action name", "7.9", swap("action act {", "action act() {"), "E1034", False),
] + [
    # -- US-207: constructs for Ticket to Ride ------------------------------------
    ("table", "7.4", swap("  counter score", TABLE + "\n  counter score"), None, True),
    ("card with faces", "7.4", swap("  counter score", FACES + "\n  counter score"), None, True),
    ("one-line faces", "3.10", swap("  counter score", "  card chip(c: colour, n: int 1 to 3) {\n    start: supply\n    faces { red, 1 }\n  }\n\n  counter score"), None, True),
    ("copies per face", "6.5", swap("  counter score", TABLE + "\n  card chip(won: bool) {\n    copies: bonus(won)\n    start: supply\n  }\n\n  counter score"), None, True),
    ("edge fields", "7.5", swap("\nzones {", BOARD + "\nzones {"), None, True),
    ("edge without fields after US-207", "7.5", swap("\nzones {", "\nboard {\n  graph map {\n    node city { north, south }\n    edge road { north_south: north, south }\n  }\n}\n\nzones {"), None, True),
    ("step guard, repeat and otherwise", "7.8", swap("step main { choose: act }", STEP), None, True),
    ("procedures and do", "7.15", swap("\nend {", PROCEDURES + "\nend {", base(stmt="do refill(actor)\n      do tidy")), None, True),
    ("turn_end trigger", "7.10", swap("\nend {", "\ntriggers {\n  trigger reset {\n    on: turn_end\n    effect {\n      score(actor) = 0\n    }\n  }\n}\n\nend {"), None, True),
    ("move with a pattern", "9.1", base(stmt="move 2 stone from supply to deck\n      move all stone from supply to deck\n      move 1 chip(red, 2) from supply to bottom of deck"), None, True),
    ("move one component", "9.8", base(stmt="move at(supply, 1) to bottom of deck\n      move top(deck) to supply"), None, True),
    ("count with a pattern", "8.6", base(req="count(supply, stone) > 0 and count(supply, chip(red, 1)) == 0"), None, True),
    ("zone as a set", "8.5", base(stmt="for x in supply {\n        score(actor) += x.n\n      }"), None, True),
    ("filters and graph functions", "8.7", base(when="connected(north, south, e for e in road if e.length > 1) or longest_trail(e.length for e in road) > 2"), None, True),
    ("filtered set in count", "8.5", base(when="count(p for p in players if seat(p) > 1) == 1 and sum(seat(p) for p in players if true) > 0"), None, True),
    ("contextual values as names", "3.7", base().replace("choose: act", "choose: draw").replace("action act {", "action draw {"), None, True),
    ("doc above a procedure", "3.4", swap("\nend {", PROCEDURES.replace("  procedure tidy {", "  /// Doc.\n  procedure tidy {") + "\nend {", base(stmt="do tidy")), None, True),
    ("pattern after the source zone", "4.3", base(stmt="move 2 from supply stone to deck"), "E1039", False),
    ("bare procedure name", "4.3", base(stmt="refill"), "E1040", False),
    ("bare call", "4.3", base(stmt="refill(actor)"), "E1040", False),
    ("while", "4.3", base(stmt="while turns < 3 {\n        score(actor) += 1\n      }"), "E1041", False),
    ("break", "4.3", base(stmt="break"), "E1041", False),
    ("a counter called loop", "4.3", base(stmt="loop = 1"), None, True),
    ("empty parentheses after a procedure name", "7.15", swap("\nend {", PROCEDURES.replace("procedure tidy {", "procedure tidy() {") + "\nend {"), "E1034", False),
    ("do with empty parentheses", "9.9", base(stmt="do tidy()"), "E1034", False),
    ("repeat that is not a boolean", "7.8", swap("step main { choose: act }", "step main {\n    repeat: 2\n    choose: act\n  }"), "E1010", False),
    ("guard after choose", "5.2", swap("step main { choose: act }", "step main {\n    choose: act\n    when: true\n  }"), "E1028", True),
    ("two otherwise lines", "5.2", swap("step main { choose: act }", "step main {\n    choose: act\n    otherwise: act\n    otherwise: act\n  }"), "E1025", True),
    ("faces in a token", "5.2", swap("    start: supply\n  }", "    start: supply\n    faces { red }\n  }"), "E1026", False),
    ("comprehension before the last argument", "4.4", base(when="connected(e for e in road, north) or true"), "E1010", False),
    ("filter outside a comprehension", "4.4", base(req="count(supply if true) > 0"), "E1010", False),
    ("empty faces", "4.1", swap("  counter score", "  card chip(c: colour) {\n    start: supply\n    faces {}\n  }\n\n  counter score"), "E1010", False),
    ("doc above a face row", "3.4", swap("  counter score", FACES.replace("      red, 1\n", "      /// Doc.\n      red, 1\n") + "\n  counter score"), "E1031", True),
    ("table row without a value", "4.2", swap("  counter score", TABLE.replace("    true: 5\n", "    true\n") + "\n  counter score"), "E1010", False),
    ("turn_end with a zone", "7.10", swap("\nend {", "\ntriggers {\n  trigger reset {\n    on: turn_end(deck)\n    effect {\n      score(actor) = 0\n    }\n  }\n}\n\nend {"), None, True),
]
