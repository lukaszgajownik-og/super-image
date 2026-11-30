# Rulesmith DSL v0 specification

Status: normative, language version `0`. Stories: US-101 (first version), US-207 (constructs for Ticket to Ride, still version `0`, section 19). Requirements: D-1 – D-4, D-8 – D-11, T-4, N-1, decisions 1, 3 and 4 of the PRD.

This document is the only contract between the sessions that build the parser and AST (US-102), the formatter (US-103), the validator (US-104), the engine (US-106 – US-111), the extensions of US-207 in all of them (US-208), the reference implementation (US-202) and the translator (M5). Two independent implementations that follow it must produce the same parse result, the same diagnostics codes, the same legal actions in the same order and the same states for the same seed and action list.

The spec is written in English because it is part of the translator prompt (T-10) and the DSL is English (decision 4).

Contents:

1. [Conventions](#1-conventions)
2. [Syntax at a glance](#2-syntax-at-a-glance)
3. [Files and lexical structure](#3-files-and-lexical-structure)
4. [Grammar](#4-grammar)
5. [Program structure](#5-program-structure)
6. [Names, scopes and types](#6-names-scopes-and-types)
7. [Game model, section by section](#7-game-model-section-by-section)
8. [Expressions](#8-expressions)
9. [Statements](#9-statements)
10. [Execution model](#10-execution-model)
11. [Randomness](#11-randomness)
12. [Actions, observations and outcomes as data](#12-actions-observations-and-outcomes-as-data)
13. [Canonical AST in JSON](#13-canonical-ast-in-json)
14. [Static validation](#14-static-validation)
15. [Diagnostic codes](#15-diagnostic-codes)
16. [Contract for the differential test](#16-contract-for-the-differential-test)
17. [Examples](#17-examples)
18. [Beyond v0](#18-beyond-v0)
19. [Changing this spec](#19-changing-this-spec)

## 1. Conventions

- **must**, **must not**, **may** are normative. Everything else explains.
- A *rule error* is an error raised while a game runs (`E3xxx`, section 10.9). A *diagnostic* is an error or warning reported before a game runs (`E1xxx`, `E2xxx`, `W2xxx`).
- `seat` numbers start at 1. Lines and columns in diagnostics start at 1, columns count Unicode scalar values (US-004 brief).
- "Declaration order" means the order in the source file, top to bottom.
- Grammar notation is described in section 4.1.
- Code examples are in the canonical form produced by the formatter (section 3.10), unless marked as a fragment or as an error.

## 2. Syntax at a glance

Fragments of every construct in canonical form. This is a cheat sheet, not one valid file: in a file, each fragment sits inside its section block (`params { ... }`), and sections come in the order of the first comment.

```text
dsl 0
// Sections, in this order: game params players components board zones setup turn actions
// procedures triggers end scoring invariants goals. A comment runs to the end of the line.
/// A doc comment describes the declaration below it.
@assume A1 "What the translator assumed about the line below, and why."
game nim {
  title: "Nim"
}
param max_take: int 1 to 20 = 3
param open_hands: bool = false
count: 2 to 4
enum suit { clubs, diamonds, hearts, spades }
table bonus(won: bool): int 0 to 5 {
  false: 0
  true: 5
}
token stone {
  copies: 3 * max_take
  start: supply
}
card playing_card(rank: int 2 to 14, suit: suit) { start: box }
card ticket(a: city, b: city, points: int 1 to 30) {
  start: box
  faces { north, south, 9 }
}
counter score per player: int 0 to 500 = 0
graph map {
  node city { north, south }
  edge road(length: int 1 to 6) { north_south: north, south, 2 }
}
zone heap per heap_name { visibility: public }
zone pile per player {
  visibility: hidden
  ordered: true
}
shuffle box
deal all from box to pile
order: seats
step draw {
  when: count(hand(actor)) < 5
  repeat: true
  choose: draw_card
}
step main {
  choose: take
  otherwise: pass
}
action take(which: heap_name, amount: int 1 to max_take) {
  require { count(heap(which)) >= amount }
  cost {
    move amount playing_card(14, spades) from pile(actor) to box
  }
  effect {
    move at(pile(actor), 1) to bottom of box
    do refill(actor)
  }
}
procedure refill(p: player) {
  move 1 from box to pile(p)
}
trigger reshuffle {
  on: emptied(draw_pile)
  when: count(discard) > 0
  effect {
    move all from discard to draw_pile
  }
}
condition out_of_cards per player {
  when: count(pile(player)) == 0
  outcome: lose(player)
}
final {
  for p in players {
    score(p) += count(hand(p)) / 2
  }
}
rank_by: score
invariant supply_empty: count(supply) == 0
goal fair_start: win_rate(seat: 1) <= 55%
// Also: visibility public, owner or hidden; outcome win(p), lose(p), draw or by_score;
// on: turn_end; a grid in board: grid field { cell square, width: 8, height: 8 }.
// Statements: move N [kind(values)] from Z to [bottom of] Z, move at(Z, i) to Z, deal,
//   shuffle Z, let x = e, let x = roll A to B, c = e, c += e, c -= e, if/else if/else,
//   for x in S (S also a zone), do procedure(args).
// Expressions: or, and, not, == != < <= > >=, e in A to B, + - * / mod, true, false,
//   count(Z, kind(values)), at(Z, i), e.field, parallel(e), bonus(won),
//   connected(x, y, e for e in road if c), longest_trail(e.length for e in road if c).
```

## 3. Files and lexical structure

### 3.1 Files

- One file is one game. There is no include, import, macro or template (D-11, report hash R-5).
- Extension `.rsm`, for example `games/nim/nim.rsm`.
- Encoding UTF-8. A byte order mark at the start is accepted and ignored. Invalid UTF-8 is error `E1003`.
- Line ends are LF. CRLF is accepted and read as LF. The formatter writes LF and a final newline. A `\r` that ends the text of a comment or doc comment line is not part of the text (as in a line that ends `\r\r\n`, or a last line that ends with `\r`), so the formatter never writes a `\r`.
- Tabs and spaces are both whitespace. The formatter indents with two spaces and writes no tabs.
- Non-ASCII characters may appear only inside comments, doc comments and string literals.

### 3.2 Version header (D-9)

The first line that is not blank and not a `//` comment must be the header:

```text
dsl 0
```

- The version is a decimal integer. v0 tools read exactly version `0`.
- Any other value (`dsl 1`, `dsl 01`, `dsl 0.1`, `dsl x`) is `E1001` "unsupported DSL version". The diagnostic points at the value and its help names the versions the tool reads: `change the header to `dsl 0` or upgrade rulesmith`.
- A file whose first significant line is not `dsl <something>` is `E1002` "missing DSL version header", with help `add `dsl 0` as the first line`.
- After `E1001` or `E1002` the parser stops and reports nothing else, because the rest of the file may be in a grammar it does not know.
- Only a `//` comment may follow the header on the same line; anything else after `dsl 0` is `E1035`. A `///` doc comment before the header is `E1031`.

### 3.3 Newlines and statements

- One item per line. An item is a declaration, a property, a statement, a condition line in `require`, a row of `faces`, of an edge type or of a table, or a block opener. A newline ends the item. There are no semicolons (`;` is `E1014`).
- The lexer emits a `NL` token for each line end, except:
  - inside parentheses `( )`, where newlines are ignored, so a long expression breaks inside parentheses;
  - directly after a comma, where the newline is ignored, so a long list breaks after a comma.
- Blank lines are allowed between items. They carry no meaning. The formatter keeps one blank line where the source has one or more, and removes blank lines directly after `{` and directly before `}`.
- `{` must be on the same line as the header it opens (`E1011` otherwise). `}` ends a block. `else` must be on the same line as the `}` before it (`E1015` otherwise).
- After an item its line must end. Another token there starts a second item on the line, `E1035`; `}` is not an item, so `}` there is `E1010` (expected end of line), as in `} }`. In a one-line block `{ X }` the token after `X` must be `}`: any other token is a second item, `E1035` (`{ visibility: public public }`), and the end of the line is `E1010` (expected `}`).

### 3.4 Comments and doc comments

- `//` starts a comment that runs to the end of the line. It may stand on its own line or after code. Comments are not part of the game, but the AST keeps them so the formatter does not lose them (section 13).
- `///` (exactly three slashes, then a non-slash or end of line) on its own line is a doc comment. Consecutive doc comment lines form one doc text: the text after `/// ` (or after `///` if no space follows) joined with `\n`. A doc comment belongs to the declaration directly below it and is part of the AST. `explain` (T-5) and the report show it.
- `////` and more slashes start an ordinary comment.
- `///` after code on the same line (`count: 2  /// two`, `enum e { a, /// x`, `}  /// done`) is `E1031`, with help `use `//` for a comment after code`. Such a comment could not keep its place: where it has none of its own (section 13.1) the formatter writes it on a line of its own, where it would become a doc comment.
- A doc comment must be directly followed by its declaration. A doc comment above anything else (a statement, a property, a section other than `game`), at the end of a block, or separated from its declaration by a blank line or a comment line is `E1031`. Blocks such as `require`, `cost`, `effect` and `final` are not declarations, so they take `//` comments only; `explain` describes them from their statements. Doc comments are written in English.
- `/* */` comments do not exist. `/*` is `E1032`.

### 3.5 Annotations (T-4)

An annotation is a line that starts with `@`. v0 defines one annotation, `@assume`:

```text
@assume A1 "A player may not pass. The rules never mention passing."
```

- Shape: `@assume`, a space, an id, a space, a string literal, end of line. Anything else on an `@assume` line is `E1029`. Any other annotation name is `E1030`; an `@` that no name follows (`@ A1 "..."`) is a malformed annotation, `E1029`.
- The id is `A` followed by a positive decimal number without leading zeros (`A1`, `A2`, `A17`). It is unique in the file (`E2030`). Ids are stable across versions of the file and the number of a removed assumption is never reused, because the questions file (US-504) and the report refer to them.
- The text says in one or two English sentences what was assumed and why something had to be assumed.
- An annotation applies to the item directly below it: a declaration, a property, a statement or a condition line. Several annotations may stand above one item. An annotation followed by a blank line, a comment line, `}` or the end of the file is `E1029`. Between the doc comment of a declaration and the declaration itself, annotations come after the doc comment lines:

  ```text
  /// Take 1 to max_take stones from one heap.
  @assume A2 "A player may take from only one heap per turn."
  action take(which: heap_name, amount: int 1 to max_take) {
  ```

- Annotations are part of the AST. `check` reports each one as warning `W2101` "unresolved assumption" (exit code stays 0) and the report lists them. The designer resolves an assumption by deleting the line (the rule is confirmed) or by changing the rule below it.
- `@assume` never changes the meaning of the game.

### 3.6 Identifiers and naming

- An identifier is `[a-z][a-z0-9_]*`, at most 64 characters, ASCII only. Case matters. A longer name is `E1037`.
- A word that contains an uppercase letter or starts with `_` is `E1009`, with help that gives the `snake_case` form (`trainCard` → `train_card`). A non-ASCII letter in a word is `E1019` (`zone ręka`).
- A local cannot share the name of a global (`E2007`, section 6.2), so a parameter cannot be named like its type. Name the type after the thing (`track`) and the parameter after its role in the action (`route`), as in `claim_route(route: track, ...)` of section 17.2.
- Naming conventions (not enforced, but the translator and all examples follow them): components and enum values are singular nouns (`stone`, `train_card`, `red`); zones are places at the table (`draw_pile`, `hand`); actions are verbs in the imperative (`take`, `claim_route`); params name the number they hold (`max_take`, `cards_per_draw`); triggers, conditions, invariants and goals are short `snake_case` phrases that read well in a report (`reshuffle`, `last_stone_taken`).

### 3.7 Keywords and predeclared names

**Keywords** are reserved by the grammar and can never be names (`E1018`). There are 64:

```text
dsl game params players components board zones setup turn actions
procedures triggers end scoring invariants goals
param enum table token card faces counter graph node edge grid cell zone step action
procedure trigger condition invariant goal per
require cost effect final
move deal shuffle let roll if else for in from to bottom of all do
and or not mod true false int bool
```

**Predeclared names** are ordinary identifiers that the language defines in the game's namespace. Declaring one of them again is `E2006`:

```text
player actor turns
count top at next seat min max any sum
neighbors adjacent parallel connected longest_trail
```

**Contextual values** are identifiers that have a meaning only as the value of one property: `seats` after `order:`; `public`, `owner` and `hidden` after `visibility:`; `win`, `lose`, `draw` and `by_score` after `outcome:`; `emptied` and `turn_end` after `on:`. They are listed here:

```text
seats public owner hidden win lose draw by_score emptied turn_end
```

They are not reserved and not predeclared, so a game may use them as names, for example an action `draw` or a counter `owner`; in their property they keep their meaning (`outcome: draw` is always the outcome). Until US-207 they were predeclared names; making them free makes previously invalid files valid, so it stays in version 0 (section 19).

**Property keys** are contextual: they are identifiers that have meaning only before `:` in a block that defines them (`title`, `count`, `copies`, `start`, `visibility`, `ordered`, `order`, `when`, `repeat`, `choose`, `otherwise`, `on`, `outcome`, `rank_by`, `width`, `height`). They are not reserved, but the convention is not to use them as names.

### 3.8 Literals

| Literal | Form | Notes |
|---|---|---|
| Integer | `0`, `12`, `10_000` | Decimal digits. `_` may stand only between two digits. No leading zero except the literal `0` itself (`010` is `E1006`). No sign: `-5` is unary minus applied to `5`. A literal above 2^53 − 1 = 9_007_199_254_740_991 is `E1007`, so that every literal is exact in JSON (section 13) |
| Fraction | `0.5`, `1e3`, `1E3` | Not a literal. `E1008` with help to use integers (D-4) |
| Boolean | `true`, `false` | Keywords |
| String | `"Nim"` | Only for labels: `title:` and `@assume`. One line. Escapes `\"`, `\\`, `\n`. Any other escape is `E1005`. A missing closing quote on the line is `E1004`. A string in an expression is `E1036`: logic uses enums, never text |
| Percent | `55%` | Integer directly followed by `%`. Only in `goals`. Elsewhere `E1021` |
| Percentage points | `3pp` | Integer directly followed by `pp`. Only in `goals`. Elsewhere `E1021` |

Ranges are written `A to B` and always include both ends. `..` and `..=` are `E1020` with help `write `A to B``. The lexer checks for `..` before it checks for fractions, so `1..20` is `E1020` (not `E1008`), while `1.5` is `E1008`.

How the lexer reads a word that starts with a digit, in this order: digits directly followed by `%` are a percent literal; digits directly followed by `pp` and then a character that cannot continue a name are a percentage-points literal; `1..` starts `E1020`. Otherwise it takes the longest run of digits, letters, `_`, and `.` followed by a digit. If the run is digits (with `_`) followed by `.` and digits, or by `e` or `E` and digits, or both, it is a fraction (`E1008`: `0.5`, `1e3`, `1E3`, `2.5e3`). Any other run that contains a letter is `E1006` (`3abc`, `1e`, `2e5x`). `1e-3` is read as the run `1e` (`E1006`).

### 3.9 Operators and punctuation

```text
{ } ( ) , : . = += -= == != < <= > >= + - * / @
```

- `:` gives a property its value or a name its type. `=` (and `+=`, `-=`) changes state in a statement or gives a default value. `==` compares. `=` inside an expression is `E1012` with help `replace `=` with `==``.
- `&&`, `||` and `!` (alone) are `E1013` with help `and`, `or` or `not`. `!=` is the inequality operator.
- `%` as an operator is `E1021` with help `use `mod` for the remainder`.

### 3.10 Canonical form

The formatter (US-103) writes exactly one text for each AST. For an AST from the parser, `parse(format(x)) == parse(x)` (equality of section 13.1) and `format(format(x)) == format(x)`. The rules, so that examples, the translator and hand edits agree:

- Two spaces of indentation per block level. No trailing whitespace, except inside the text of a comment or doc comment, which the AST keeps verbatim (section 13.1). File ends with one newline.
- The header `dsl 0` is the first line (after the `//` comments above it, if any), followed by one blank line. Sections are separated by one blank line. Comments after the last section follow it after one blank line.
- One space around binary operators, after `:` and `,`, around `{` that opens a block, and inside a one-line block (`{ visibility: public }`). No space inside parentheses. No space after unary `-`; one space after `not`.
- A trailing `//` comment is separated from the code by two spaces. It stands on the item's line; for an item that opens a multi-line block, after its `{`; when a list in the item's first line is broken (see below), on the last line of the list (`) {`, `}` or the last name), because a line end after `(` or `,` is not a token and a comment there would have no place of its own (section 13.1).
- Above an item, in this order: one blank line if `blank_line_before`, its `//` comments, its doc comment (`/// text`, or `///` for an empty line), its `@assume` lines. Comments without a place of their own are among the `//` comments (section 13.1).
- **Width.** A line fits when it takes at most 100 columns, indentation included. Columns count Unicode scalar values (section 1). Comments do not count: the formatter never moves or breaks anything because of a comment's length.
- **One-line blocks.** A block is written on one line when all of these hold: it is not a section block; it is not a statement block (`setup`, `cost`, `effect`, `final`, `if`, `else`, `for`, `procedure`); it has exactly one item; that item is itself written on one line (a nested block or a list broken over lines makes the outer block multi-line too); that item has no doc comment, annotation or comment; the block has no comment before its `}`; and the line fits. Otherwise the block has one item per line. So `zone taken { visibility: public }` and `require { count(heap(which)) >= amount }` are one line, but `effect { ... }` with one statement is always three lines.
- **Lists** (enum values, node names, card and edge fields, action, procedure and table parameters, `choose:`, `rank_by:`) are on one line when that line fits, with what follows the list on it (` {` of a block). Otherwise each element is on its own line, indented one level, with a trailing comma (inside `{ }` and `( )`), or with the line broken after commas (`choose:`, `rank_by:`): the first name stays after `choose:`, each further one is on its own line one level deeper.
- A trailing comma in a one-line list is removed.
- **Expressions are never broken.** An expression, a type or a zone reference stays on the line of its item even when the line is longer than 100 columns, and a line break that the source has inside parentheses or after a comma of a call is removed. A rule that does not fit reads better split into `let` statements, a procedure or a table than broken across lines.
- **Integer literals** from 1_000 up are written with `_` between groups of three digits counted from the right (`1_000`, `100_000`, `9_007_199_254_740_991`); smaller ones have no `_` (`999`). The AST holds only the value (section 13.3), so `2000` and `2_0_00` become `2_000`. The same holds for percentages and percentage points in goals.
- **Strings** (`title:`, `@assume`) are written with the escapes of section 3.8, `\"`, `\\` and `\n`, and every other character as it is.
- **Canonical choices.** Where two forms mean the same, examples and the translator use the first: `move 1 from z to b` rather than `move top(z) to b`; `top(z)` rather than `at(z, 1)` for an ordered zone; `count(z, k(v))` rather than `count(x for x in z if ...)` for components of one face; `count(s)` rather than a filter that is always true; `all(b for x in s if c)` rather than `all(not c or b for x in s)`. The formatter does not rewrite one into the other: it keeps the AST, parentheses included (`paren` nodes, section 13.3). For an AST that was not produced by the parser and lacks parentheses that the precedence of section 4.4 needs, it adds them, so the text keeps the meaning of the tree.
- **Rows** (a row of `faces`, an edge, a table row) are one line each, values separated by `, ` and a table key from its value by `: `. A row longer than 100 columns breaks after a comma, the continuation indented one level; each line takes as many values as fit.
- A boolean property whose value is its default is not written (`ordered: false`, `repeat: false`): the AST stores only the bool, not whether it was written. It is written when it has trivia (a blank line before it, a comment or `@assume`, an entry of `property_trivia`), which would be lost otherwise. Other properties with defaults keep what is written: `copies: 1` stays, because the AST holds the expression (`null` when `copies` is absent). `count: 2 to 2` is written `count: 2`.
- Empty sections are removed, unless they have trivia (a comment, `@assume` or trailing comment, an entry of `section_trivia`): the AST of an empty section is the same as of an absent one. An empty `require` block without trivia (a comment, `@assume` or comment before its `}`) is removed for the same reason; the parser then treats the block after it as the first item of the action (section 13.1), so its blank line goes too. Empty `cost`, `effect` and `final` blocks are kept, written over two lines (`effect {` and `}`): the AST tells an empty block (`[]`) from an absent one (`null`).

## 4. Grammar

### 4.1 Notation

The grammar is EBNF in the W3C style: `rule ::= ...`, `|` for choice, `?` for optional, `*` for zero or more, `+` for one or more, parentheses for grouping. Terminals are in double quotes. Token classes are in capitals:

| Token | Meaning |
|---|---|
| `IDENT` | Identifier (section 3.6) that is not a keyword |
| `INT` | Integer literal |
| `STRING` | String literal |
| `PERCENT`, `PP` | `55%`, `3pp` |
| `NL` | End of line (section 3.3) |
| `DOC` | One doc comment line |
| `ANNOTATION` | One `@assume` line: id and text |
| `EOF` | End of file |

Comments are trivia and never appear as tokens. Quoted terminals that are keywords (section 3.7) are keyword tokens. Quoted property keys (`"title"`, `"count"`, `"copies"`, `"start"`, `"visibility"`, `"ordered"`, `"order"`, `"when"`, `"repeat"`, `"choose"`, `"otherwise"`, `"on"`, `"outcome"`, `"rank_by"`, `"width"`, `"height"`) are `IDENT` tokens with that spelling, followed by `:`.

Two meta-rules are used throughout:

```ebnf
prefix       ::= ( DOC NL )* ( ANNOTATION NL )*
block(X)     ::= "{" NL+ ( prefix X NL+ )* "}"      (* multi-line *)
               | "{" X "}"                           (* one line, exactly one item, no prefix *)
```

`block(X)` is a block whose items are `X`. A `DOC` in a prefix is allowed only when the item is a declaration (section 3.4). There is no empty one-line block: `{}` and `{ }` are `E1010`, with help `put `}` on its own line, or remove the empty block`. An empty block is written over two lines (`invariants {` and `}`); the grammar allows it, section 5.2 decides whether a block may be empty, and the formatter removes empty sections and empty `require` blocks without comments and keeps empty `cost`, `effect` and `final` blocks (section 3.10). Items inside one block may be in any grammatical order; the required order is checked afterwards (`E1028`, section 5.2).

### 4.2 File and sections

```ebnf
file             ::= NL* header ( NL+ prefix section )* NL* EOF
header           ::= "dsl" INT

section          ::= game_section | params_section | players_section
                   | components_section | board_section | zones_section
                   | setup_section | turn_section | actions_section
                   | procedures_section                    (* US-207 *)
                   | triggers_section | end_section | scoring_section
                   | invariants_section | goals_section

game_section       ::= "game" IDENT block(game_item)
game_item          ::= "title" ":" STRING

params_section     ::= "params" block(param_decl)
param_decl         ::= "param" IDENT ":" param_type "=" param_value
param_type         ::= "int" signed_int "to" signed_int | "bool"
param_value        ::= signed_int | "true" | "false"
signed_int         ::= "-"? INT

players_section    ::= "players" block(players_item)
players_item       ::= "count" ":" INT ( "to" INT )?

components_section ::= "components" block(component_decl)
component_decl     ::= enum_decl | token_decl | card_decl | counter_decl
                     | table_decl                          (* US-207 *)
enum_decl          ::= "enum" IDENT name_list
name_list          ::= "{" NL* IDENT ( "," IDENT )* ","? NL* "}"
token_decl         ::= "token" IDENT block(component_item)
card_decl          ::= "card" IDENT "(" field ( "," field )* ","? ")" block(card_item)
component_item     ::= "copies" ":" expr | "start" ":" zone_ref
card_item          ::= component_item | "faces" block(face_row)       (* US-207 *)
face_row           ::= expr ( "," expr )*                             (* US-207 *)
table_decl         ::= "table" IDENT "(" field ( "," field )* ","? ")" ":" type
                       block(table_row)                               (* US-207 *)
table_row          ::= table_key ( "," table_key )* ":" expr          (* US-207 *)
table_key          ::= signed_int | "true" | "false" | IDENT          (* US-207 *)
counter_decl       ::= "counter" IDENT ( "per" IDENT )? ":" "int" arith "to" arith "=" arith
field              ::= IDENT ":" type
type               ::= "int" arith "to" arith | "bool" | IDENT

board_section      ::= "board" block(board_decl)
board_decl         ::= graph_decl | grid_decl
graph_decl         ::= "graph" IDENT block(graph_item)
graph_item         ::= node_decl | edge_decl
node_decl          ::= "node" IDENT name_list
edge_decl          ::= "edge" IDENT ( "(" field ( "," field )* ","? ")" )?
                       block(edge_item)                               (* US-207 *)
edge_item          ::= IDENT ":" IDENT "," IDENT ( "," expr )*        (* US-207 *)
grid_decl          ::= "grid" IDENT block(grid_item)
grid_item          ::= cell_decl | "width" ":" arith | "height" ":" arith
cell_decl          ::= "cell" IDENT

zones_section      ::= "zones" block(zone_decl)
zone_decl          ::= "zone" IDENT ( "per" IDENT )? block(zone_item)
zone_item          ::= "visibility" ":" IDENT | "ordered" ":" ( "true" | "false" )

setup_section      ::= "setup" block(statement)

turn_section       ::= "turn" block(turn_item)
turn_item          ::= "order" ":" IDENT | step_decl
step_decl          ::= "step" IDENT block(step_item)
step_item          ::= "when" ":" expr | "repeat" ":" ( "true" | "false" )  (* US-207 *)
                     | "choose" ":" IDENT ( "," IDENT )*
                     | "otherwise" ":" IDENT                          (* US-207 *)

actions_section    ::= "actions" block(action_decl)
action_decl        ::= "action" IDENT ( "(" field ( "," field )* ","? ")" )? block(action_item)
action_item        ::= "require" block(expr) | "cost" block(statement) | "effect" block(statement)

procedures_section ::= "procedures" block(procedure_decl)             (* US-207 *)
procedure_decl     ::= "procedure" IDENT ( "(" field ( "," field )* ","? ")" )?
                       block(statement)                               (* US-207 *)

triggers_section   ::= "triggers" block(trigger_decl)
trigger_decl       ::= "trigger" IDENT ( "per" IDENT )? block(trigger_item)
trigger_item       ::= "on" ":" event | "when" ":" expr | "effect" block(statement)
event              ::= IDENT ( "(" zone_ref ")" )?            (* emptied(Z), turn_end; US-207 *)

end_section        ::= "end" block(condition_decl)
condition_decl     ::= "condition" IDENT ( "per" IDENT )? block(condition_item)
condition_item     ::= "when" ":" expr | "outcome" ":" outcome
outcome            ::= IDENT ( "(" expr ")" )?                (* win(p), lose(p), draw, by_score *)

scoring_section    ::= "scoring" block(scoring_item)
scoring_item       ::= "final" block(statement) | "rank_by" ":" IDENT ( "," IDENT )*

invariants_section ::= "invariants" block(invariant_decl)
invariant_decl     ::= "invariant" IDENT ":" expr

goals_section      ::= "goals" block(goal_decl)
goal_decl          ::= "goal" IDENT ":" goal_expr
```

Declarations, for the purpose of `DOC` (section 3.4): `game_section`, `param_decl`, `enum_decl`, `table_decl`, `token_decl`, `card_decl`, `counter_decl`, `graph_decl`, `node_decl`, `edge_decl`, `edge_item`, `grid_decl`, `zone_decl`, `step_decl`, `action_decl`, `procedure_decl`, `trigger_decl`, `condition_decl`, `invariant_decl`, `goal_decl`.

Rows of `faces` and of a table are not declarations: they take `//` comments and `@assume` only.

### 4.3 Statements

```ebnf
statement     ::= move_stmt | deal_stmt | shuffle_stmt | let_stmt
                | assign_stmt | if_stmt | for_stmt
                | move_one_stmt | do_stmt                         (* US-207 *)

move_stmt     ::= "move" amount pattern? "from" zone_ref "to" ( "bottom" "of" )? zone_ref
pattern       ::= IDENT ( "(" args ")" )?                         (* US-207 *)
move_one_stmt ::= "move" arith "to" ( "bottom" "of" )? zone_ref   (* US-207 *)
do_stmt       ::= "do" IDENT ( "(" args ")" )?                    (* US-207 *)
deal_stmt     ::= "deal" amount "from" zone_ref "to" IDENT
amount        ::= "all" | arith
shuffle_stmt  ::= "shuffle" zone_ref
let_stmt      ::= "let" IDENT "=" ( "roll" arith "to" arith | expr )
assign_stmt   ::= state_ref ( "=" | "+=" | "-=" ) expr
if_stmt       ::= "if" expr block(statement)
                  ( "else" "if" expr block(statement) )*
                  ( "else" block(statement) )?
for_stmt      ::= "for" IDENT "in" set_expr block(statement)

zone_ref      ::= IDENT ( "(" expr ")" )?
state_ref     ::= IDENT ( "(" expr ")" )?
set_expr      ::= arith ( "to" arith )?
```

- `roll` may appear only directly after `let x =`. `roll` anywhere else is `E1033`.
- `elif`, `elsif`, `elseif` are `E1015` with help `write `else if``.
- A component pattern written after the source zone (`move 2 from hand(actor) train_card(red) to discard`) is `E1039`, with help `write the pattern before `from`: `move 2 train_card(red) from hand(actor) to discard``.
- A statement that is only a name or a call (`refill_market`, `draw_card(actor)`) is `E1040`, with help `call a procedure with `do <name>``.
- `while`, `loop`, `break` and `continue` at the start of a statement that is not an assignment are `E1041` (a counter may still be called `loop`: `loop = 1` is an assignment), with help `loop over a finite set with `for x in 1 to N` and test the condition with `if`` (D-3).

### 4.4 Expressions

```ebnf
expr          ::= or_expr
or_expr       ::= and_expr ( "or" and_expr )*
and_expr      ::= not_expr ( "and" not_expr )*
not_expr      ::= "not" not_expr | cmp_expr
cmp_expr      ::= arith ( cmp_op arith | "in" arith "to" arith )?
cmp_op        ::= "==" | "!=" | "<" | "<=" | ">" | ">="
arith         ::= term ( ( "+" | "-" ) term )*
term          ::= unary ( ( "*" | "/" | "mod" ) unary )*
unary         ::= "-" unary | postfix
postfix       ::= primary ( "." IDENT )*
primary       ::= INT | "true" | "false" | "players" | IDENT
                | call | "(" expr ")"
call          ::= ( IDENT | "all" ) "(" ( args | ( expr "," )* comprehension )? ")"
args          ::= expr ( "," expr )* ","?
comprehension ::= expr "for" IDENT "in" set_expr ( "if" expr )?   (* US-207 *)
```

Two restrictions that the grammar alone does not express, both checked by the parser:

- `and` and `or` must not appear at the same parenthesis level (`E1016`, help: add parentheses). `a and b and c` and `a or b or c` are fine. `not` binds tighter than both.
- A comparison cannot be an operand of another comparison: `a < b < c` is `E1017`. (The grammar already makes `cmp_expr` non-associative; the dedicated code gives a better message.)

Nesting is limited to 20 levels (`E1038`), so that no file can make a recursive parser or a recursive reader of the AST run out of stack, and the JSON of every AST the parser accepts stays within the 128 levels that common JSON readers allow (section 13.1). The section block is level 1. Every block inside it adds one level: a declaration body, `require`, `cost`, `effect`, `final`, and the block of `if`, `else if`, `else` and `for`. In an expression, the expression itself is at the level of its item, and each of these adds one level for what it contains: parentheses, a call or comprehension (its arguments), unary `-` and `not`, a comparison or `in`, and every operator of a chain (`and`, `or`, `+`, `-`, `*`, `/`, `mod`, `.`), so `a + b + c` is two levels deeper than `a`. A range `A to B` and the key of a zone or counter reference add none. The limit is the same for every construct: a file with exactly 20 levels parses, a file with 21 is `E1038`, reported where the 21st level starts. Real rules stay far below it: Nim reaches 5 levels, War 6, and the route-building sketch of section 17.2 (`games/rail-sketch/rail_sketch.rsm`) at most 11, at `if connected(t.a, t.b, r for r in track if claimed_by(r) == seat(p))` in `scoring.final`.

Precedence, from loosest to tightest: `or`; `and`; `not`; comparisons and `in`; `+ -`; `* / mod`; unary `-`; `.` and calls. Binary operators of the same level associate to the left.

### 4.5 Goals

Goals have their own small expression grammar, because they speak about metrics, not about game state:

```ebnf
goal_expr     ::= metric ( cmp_op goal_value | "in" goal_value "to" goal_value )
metric        ::= IDENT ( "(" metric_arg ( "," metric_arg )* ")" )?
metric_arg    ::= IDENT ( ":" ( goal_value | IDENT ) )? | goal_value
goal_value    ::= "-"? ( INT | PERCENT | PP )
```

## 5. Program structure

### 5.1 Sections

Sections appear in this fixed order. Each appears at most once (`E1023`). An unknown word at top level is `E1024`. A section out of order is `E1022` with help naming where it belongs ("move `params` above `players`"). Empty sections are allowed by the parser when written over two lines (`invariants {` and `}` on its own line; `invariants {}` is `E1010`, section 4.1) and removed by the formatter unless a comment is attached to them (section 3.10).

| # | Section | Required | Content |
|---|---|---|---|
| 1 | `game` | yes | Name, `title`, doc comment with a one-paragraph description |
| 2 | `params` | no | Named parameters with type and default (D-8) |
| 3 | `players` | yes | `count` |
| 4 | `components` | no | `enum`, `table`, `token`, `card`, `counter` |
| 5 | `board` | no | `graph`, `grid` |
| 6 | `zones` | no | `zone` |
| 7 | `setup` | no | Statements run once at the start |
| 8 | `turn` | yes | `order` and `step`s |
| 9 | `actions` | yes | `action` |
| 10 | `procedures` | no | `procedure`: named blocks of statements (section 7.15) |
| 11 | `triggers` | no | `trigger` |
| 12 | `end` | yes | `condition` |
| 13 | `scoring` | no | `final` and `rank_by` |
| 14 | `invariants` | no | `invariant` |
| 15 | `goals` | no | `goal` |

A missing required section is `E2001`.

### 5.2 Order inside blocks

Where a block has several kinds of items, they come in this order. Out of order is `E1028` with help naming the right place. Each property appears at most once (`E1025`); a property the block does not define is `E1026`; a required property that is missing is `E1027`.

| Block | Items, in order | Required |
|---|---|---|
| `game` | `title` | `title` |
| `players` | `count` | `count` |
| `token` | `copies`, `start` | `start` (`copies` defaults to 1) |
| `card` | `copies`, `start`, `faces` | `start` (`copies` defaults to 1; without `faces` the faces are all field combinations, section 7.4) |
| `graph` | `node` declarations, then `edge` declarations | at least one `node` |
| `grid` | `cell`, `width`, `height` | all three |
| `zone` | `visibility`, `ordered` | `visibility` (`ordered` defaults to `false`) |
| `turn` | `order`, then `step`s | `order`, at least one `step` |
| `step` | `when`, `repeat`, `choose`, `otherwise` | `choose` (`repeat` defaults to `false`) |
| `action` | `require`, `cost`, `effect` | none (each block at most once) |
| `trigger` | `on`, `when`, `effect` | `on`, `effect` |
| `condition` | `when`, `outcome` | both |
| `scoring` | `final`, `rank_by` | `rank_by` |

Declarations inside sections may come in any order, except that their order defines the canonical orders of section 6.4 and section 10.

## 6. Names, scopes and types

### 6.1 One namespace per game

Every name introduced at the top of a section is global and unique in the whole file: the game name, params, enums and their values, tables, component kinds, counters, graphs, node types and node values, edge types and edge values, grids and cell types, zones, steps, actions, procedures, triggers, conditions, invariants and goals. A second declaration of the same name, or a declaration of a predeclared name, is `E2006` (help: pick another name, and the line of the first one). So an enum value `red` and a zone `red` cannot both exist.

Card fields (`rank`, `suit`) and edge fields (`length`) are attributes, not global names. They live in their component kind or edge type and are reached only with `.` (`card.rank`, `r.length`), so `suit: suit` and `color: color` are allowed. Every edge also has the attributes `a` and `b` (section 7.5), so an edge field must not be called `a` or `b` (`E2045`).

An enum value belongs to exactly one enum. When two domains of a game share values (card faces and route colors both have `red`), the game declares one enum with all of them; a value that cannot occur in one use (a `gray` card) is simply never legal there, and a card face that does not exist gets `copies` 0 (section 7.4).

### 6.2 Local names

Local names are introduced by action and procedure parameters, `let`, `for` and comprehension variables, and by `per` keys of conditions and triggers (section 7.10, 7.11). A local name is visible from its introduction to the end of the enclosing block (for `for` and comprehensions: inside the body and the `if` filter only; for action and procedure parameters: in the whole action or procedure). Table parameters are not locals: they exist only as the column names of the table.

A local name must not be equal to a global name, a predeclared name or another local name visible at that point (`E2007`, help: pick another name). There is no shadowing, with one exception:

**`per` keys.** `condition c per K` and `trigger t per K` bind the name `K` itself (`player`, or the name of an enum, node, edge or cell type) to the current key value, inside the body of that declaration and nowhere else. There `K` hides the type of the same name: it is a value, and using it as a set (`for x in K`, `count(K)`) or as a type is `E2008`. This binding is not `E2007`. Every other local name in the body must still differ from `K` and from all other names (`E2007`). Zones and counters with `per` have no body, so they bind nothing.

Locals are immutable. Assigning to a local, a param or anything other than a counter is `E2020`.

### 6.3 Types

| Type | Values | Written as | Operations |
|---|---|---|---|
| `int` | 64-bit signed integers | literals, arithmetic | arithmetic, comparisons |
| `bool` | `false`, `true` | `true`, `false`, comparisons | `and`, `or`, `not`, `==`, `!=` |
| enum `E` | values of `E` in declaration order | the value name: `left` | `==`, `!=` |
| `player` | seats `1` to `n` | `actor`, `next(p)`, loop over `players`, `per player` key | `==`, `!=`, `seat(p)`, `next(p)` |
| node type `N` | nodes of `N` in declaration order | the node name: `boston` | `==`, `!=`, `neighbors`, `adjacent` |
| edge type `R` | edges of `R` in declaration order | the edge name | `==`, `!=`, `.a`, `.b`, `.field`, `parallel` |
| cell type `C` | cells of a grid | `square(x, y)` | `==`, `!=`, `.x`, `.y`, `neighbors`, `adjacent` |
| component | one physical component | `top(z)`, `at(z, i)`, the variable of `for x in z` | `.attribute`; `move x to z` (section 9.8) |

There are no implicit conversions: `bool` is not `int`, enum values of different enums never compare, an `int` is never a player.

Zones and sets are not values. A zone reference may appear only where a zone is expected (`count`, `top`, `at`, `move`, `deal`, `shuffle`, `emptied`, `start`) or as a set. A set may appear only after `in` in `for` and comprehensions, and in `count(...)`. A component pattern (section 8.6) is not a value either: it appears only in `move` and as the second argument of `count`.

**Finite types** are `bool`, `int A to B` (with constant bounds), enums, `player`, node types, edge types and cell types. Only finite types may be:

- the type of an action, procedure or table parameter, or of a card or edge field (card and edge fields may not be `player`),
- a `per` key of a zone, counter, condition or trigger (`player`, enum, node, edge or cell type only),
- iterated with `for` or a comprehension, through the sets of section 8.5.

### 6.4 Canonical orders

Every iteration and every listing uses these orders. There is no other order in the language.

| Domain | Order |
|---|---|
| `players`, `player` | seats ascending: 1, 2, ..., n |
| enum, node type, edge type | declaration order |
| `bool` | `false`, `true` |
| `int A to B`, `A to B` | ascending from A to B; empty if A > B |
| cell type of a `width` × `height` grid | row-major: `y` from 1 to `height`, and for each `y`, `x` from 1 to `width` |
| `neighbors(x)`, `parallel(e)` | the canonical order of its type, filtered |
| a zone instance as a set | its storage order (section 7.6): from the top for an ordered zone, ascending id for an unordered one, taken once when the set is evaluated |
| a filtered set or comprehension (`... for x in S if c`) | the order of `S`, filtered |
| component ids of a card with `faces` | row order, then copies (section 7.4) |
| table rows | the canonical order of the parameter combinations |
| steps | declaration order (section 7.8) |
| parameter combinations | lexicographic: the first parameter varies slowest |
| zone instances | zone declaration order, then key order |
| counter instances | counter declaration order, then key order |
| condition and trigger instances | declaration order, then key order |

### 6.5 Constant expressions

Some positions need a value that is known when a game is created, before setup: `copies`, counter ranges and defaults, ranges in types (`int 1 to max_take`), grid `width` and `height`, keys in `start` and `emptied`, the values of `faces` rows and edge rows, and the values of table rows.

A constant expression is built only from integer and boolean literals, enum, node and edge values, params, `count(players)`, the operators of section 8, `min`/`max` and table calls with constant arguments. In `copies` of a card, the card's own fields are constants too: `copies` is evaluated once per face, with the fields bound to that face's values (`copies: train_copies(face)`). Inside `copies` a field name refers to the field, even when a global has the same name (`card playing_card(rank: ..., suit: suit)`: in its `copies`, `suit` is the field value, not the enum); this binding is not `E2007`, by the same reasoning as `per` keys (section 6.2). Anything else in these positions is `E2013`. A table call in a constant expression must not reach the same table again through its rows (`E2041`), so evaluation always ends. Constant expressions are evaluated once per game instance, after params and the player count are known (section 10.2).

Param types and defaults are stricter: they must be literals (`signed_int`, `true`, `false`), because they define what may be overridden before any expression can be evaluated.

## 7. Game model, section by section

### 7.1 `game`

```text
/// Nim, normal play. Stones lie in three heaps. On your turn, take
/// one or more stones from a single heap. Whoever takes the last
/// stone wins.
game nim {
  title: "Nim"
}
```

The name is the game's identifier in reports. `title` is the human label. The doc comment is the one-paragraph description used by `explain`.

### 7.2 `params` (D-8)

```text
params {
  /// Most stones a player may take in one turn.
  param max_take: int 1 to 20 = 3

  /// Play with open hands.
  param open_hands: bool = false
}
```

- Type `int A to B` with literal bounds (A ≤ B, else `E2014`) or `bool`. The default is a literal of that type within the range (`E2014`).
- Every bound and default must be within ±(2^53 − 1).
- A param is a constant in every expression. Its value is the default unless the game is created with an override (US-105). Overrides are by name; an unknown name is `E2035`; a value of the wrong type or outside the range is `E2036`.
- Any number the designer will want to tune should be a param (brief principle 5).

### 7.3 `players`

```text
players {
  count: 2 to 4
}
```

- `count: N` or `count: A to B`, integer literals with 1 ≤ A ≤ B ≤ 64 (`E2029` otherwise).
- The player count is chosen when a game is created. A count outside the range is `E2037`.
- Seats are numbered 1 to n. Seat 1 has the first turn. Rotating seats between games is the simulator's job, not the rules'.

### 7.4 `components`

#### Enums

```text
/// The four suits.
enum suit { clubs, diamonds, hearts, spades }
```

An enum is a finite type. Its values are global names. It must have at least one value.

#### Tokens and cards

```text
/// A plain stone. All stones are identical.
token stone {
  copies: left_size + middle_size + right_size
  start: supply
}

/// One card for each rank and suit: 52 cards.
card playing_card(rank: int 2 to 14, suit: suit) { start: box }
```

- A *component kind* is a `token` (no fields: all copies identical) or a `card` (one or more fields: one component per combination of field values). A card with no fields is written as a `token` (one way per thing).
- Field types are finite types other than `player`. Ranges of `int` fields are constant expressions and must be within ±(2^53 − 1).
- `copies` (constant expression, default 1) is the number of components per combination. It must be ≥ 0 when the game is created (`E2034`).
- `start` is the zone instance that holds all components of the kind before setup. It is a zone name, or a zone name with a constant key (`start: heap(left)`); a `per player` zone cannot be a start (`E2023`).
- The number of components never changes during a game (F-1). There is no statement that creates or destroys a component: components only move.
- At most 1_048_576 components per game instance (`E2033`).

**Component identity.** When a game is created, every component gets an id: an integer from 0 up. Ids are assigned by kind in declaration order; within a kind, by field combination in the canonical order of section 6.4 (first field slowest); within a combination, copies one after another. For `playing_card(rank: int 2 to 14, suit: suit)` that is id 0 = (2, clubs), 1 = (2, diamonds), 2 = (2, hearts), 3 = (2, spades), 4 = (3, clubs), ..., 51 = (14, spades).

The *face* of a component is its kind and field values. Copies have equal faces and different ids. Ids are an implementation detail of the state: they never appear in observations (section 12.2) and no expression can read them.

#### Cards with listed faces

```text
/// A ticket scores its points if its owner connects its two towns.
card ticket(a: town, b: town, points: int 1 to 30) {
  start: ticket_deck
  faces {
    ashford, bramble, 3
    ashford, corrin, 4
  }
}
```

- When the faces of a card are not all combinations of its fields, the card lists them in `faces`: one row per face, the field values in field order, separated by commas. The faces of the card are exactly the rows, in row order. Without `faces` a card has every combination (`card playing_card(...)` above).
- Row values are constant expressions (section 6.5) of the field types, in range (`E2008` for the type, `E2014` for the range). A row with too many or too few values is `E2043`. Two rows with the same values are `E2044`, with help `use `copies:``: one way per thing. The type and the row count are checked by the validator; the range and equal rows are checked when the game is created (section 10.2, step 2), because a value may use params, and also by the validator when the values are literals.
- **Ids.** Component ids follow the rows: the first row's copies, then the second row's, and so on. `ticket` above has ids k and k + 1, where k is the number of components declared before it.
- **Copies per face.** In `copies` of a card, with or without `faces`, the card's fields are constants bound to the face being created (section 6.5), so the number of copies may depend on the face. With a table (below):

  ```text
  /// Eight cards of each color, ten locomotives, no gray cards.
  card train_card(face: color) {
    copies: train_copies(face)
    start: train_deck
  }
  ```

  A face with 0 copies has no components and no ids; the ids of the following faces move up. With `enum color { red, blue, green, locomotive, gray }` and the table below, `train_card` has ids 0 to 7 red, 8 to 15 blue, 16 to 23 green, 24 to 33 locomotives, and no gray card.

#### Tables

```text
/// Points for claiming a track of each length.
table track_points(length: int 1 to 4): int 1 to 10 {
  1: 1
  2: 3
  3: 5
  4: 8
}

/// Copies of each train card face.
table train_copies(face: color): int 0 to 20 {
  red: 8
  blue: 8
  green: 8
  locomotive: 10
  gray: 0
}
```

- A table is a named, constant function from its parameters to a value: one row per combination of parameter values, written `keys: value`. It replaces chains of `if` for scoring tables and per-face numbers, and it is the only way to name a computed value (there are no user functions, section 10.8).
- Parameters have finite types (section 6.3) other than `player` and cell types, because every key is written as a literal. The bounds of an `int` parameter are literals (`int 1 to 6`, not `int 1 to max_length`; `E2013`), so that the rows can be checked before params are known. The result type follows `:` after the parameter list (`int A to B`, `bool` or the name of an enum, node or edge type).
- The rows list every combination of parameter values exactly once, in the canonical order of section 6.4 (first parameter slowest), keys separated by commas: `ashford, bramble: 3`. Keys are literals: integers (with `-`), `true`, `false`, or enum, node or edge values (`red`). A missing, extra, repeated or misplaced row is `E2042`, with help naming the first key that is wrong; a row with the wrong number of keys is `E2043`.
- Values are constant expressions (section 6.5) of the result type, and must be in its range (`E2014`, checked when the game is created, because a value may use params).
- `track_points(r.length)` evaluates its arguments left to right and returns the value of the matching row. An argument outside the parameter's type (an `int` outside its range) is rule error `E3015`. Tables are constants, not state.

#### Counters

```text
/// Points of each player.
counter score per player: int 0 to 500 = 0

/// Rounds played so far.
counter round: int 0 to 1_000 = 0
```

- A counter is a named integer in the state, optionally one per key (`per player`, `per` an enum, node, edge or cell type).
- The range and the default are constant expressions within ±(2^53 − 1). The range is required. The default must be in the range (`E2014`).
- A counter is read as `score(p)` or `round` and changed only by assignment (section 9.5). A value outside the range is never clipped or wrapped: it is rule error `E3002` (in a `cost`, it makes the action illegal, section 10.3).
- In v0 every counter is public (section 12.2).

### 7.5 `board`

Boards define finite types for places and connections. State on a board lives in zones and counters keyed by those types (`zone station per city`, `counter claimed per route: int 0 to 4 = 0`).

Nim and War have no board. US-207 added edge fields and the graph functions of section 8.7 for Ticket to Ride (US-201).

#### Graphs

```text
board {
  /// The rail network.
  graph network {
    /// Cities on the map.
    node city { atlanta, boston, chicago, nashville }

    /// Routes between cities. A double route is two edges.
    edge route {
      atlanta_nashville: atlanta, nashville
      boston_chicago: boston, chicago
      boston_chicago_2: boston, chicago
    }
  }
}
```

- A graph has one or more `node` declarations and zero or more `edge` declarations. Each `node` declaration defines a node type and its values (global names), like an enum. Each `edge` declaration defines an edge type: one named edge per line, with its two end nodes. End nodes must be nodes of the same graph, may be of different node types, and must be different (`E2031`).
- Edges are undirected. Several edges may join the same two nodes.
- `e.a` and `e.b` are the two end nodes as written. `adjacent(x, y)` is `true` if some edge of the graph joins `x` and `y` (in either direction). `neighbors(x)` is the set of nodes joined to `x` by an edge of the graph. If a graph has several node types, `neighbors(x)` has the type of the nodes on the other ends and all of them must be of one type (`E2008` otherwise).
- The graph name itself is used only in reports.

**Edge fields.** An edge type may declare fields, like a card. Each edge row then lists its two end nodes and one value per field, in field order:

```text
board {
  /// The rail network of the sketch in section 17.2.
  graph network {
    /// Towns on the map.
    node town { ashford, bramble, corrin, dunmore }

    /// Tracks with their length and color. Two tracks that join the
    /// same towns form a double track.
    edge track(length: int 1 to 4, color: color) {
      ashford_bramble: ashford, bramble, 2, red
      bramble_corrin: bramble, corrin, 1, blue
      bramble_corrin_2: bramble, corrin, 1, green
      corrin_dunmore: corrin, dunmore, 4, gray
    }
  }
}
```

- One row holds everything about one edge, so a map is one table with one line per edge (brief principle 7: one place for one thing).
- Field types are finite types other than `player`; values are constant expressions of those types and in range (`E2008`, `E2014`). A row with the wrong number of values is `E2043`. Fields `a` and `b` are reserved for the end nodes (`E2045`).
- `e.length` reads a field of the edge value `e`. Fields are constants, not state: state that changes during a game (who claimed a track) lives in counters keyed by the edge type (`counter claimed_by per track`).
- `parallel(e)` is the set of the other edges of the same edge type that join the same two nodes as `e`, in declaration order (section 6.4); it is empty for a single track. It expresses double routes without storing the twin twice.

#### Grids

```text
board {
  /// The playing field.
  grid field {
    cell square
    width: 8
    height: 8
  }
}
```

- `cell square` names the cell type. `width` and `height` are constant expressions ≥ 1 (`E2032`).
- A cell is written `square(x, y)` with 1 ≤ x ≤ width and 1 ≤ y ≤ height. Out of bounds at run time is rule error `E3013`. `c.x` and `c.y` read the coordinates.
- Adjacency is orthogonal: `square(x, y)` neighbours `square(x, y - 1)`, `square(x - 1, y)`, `square(x + 1, y)` and `square(x, y + 1)` when they exist. `neighbors(c)` lists them in canonical cell order (section 6.4, row-major), which is the order just given: the row above, then the same row from left to right, then the row below.

### 7.6 `zones`

```text
zones {
  /// Stones waiting to be placed during setup.
  zone supply { visibility: public }

  /// Face-down pile. Nobody sees its order, not even the owner.
  zone pile per player {
    visibility: hidden
    ordered: true
  }

  /// Cards in hand, seen only by their owner.
  zone hand per player { visibility: owner }
}
```

- A zone holds components. `zone z per K` is one zone instance per value of the finite type `K` (`player`, enum, node, edge or cell type), referred to as `z(k)`. A zone without `per` is referred to as `z`. Using a key with an unkeyed zone, or no key with a keyed zone (outside `deal`), is `E2009`.
- `visibility` is required, because a forgotten visibility would leak hidden information to bots (E-5, B-5):
  - `public`: everyone sees the contents;
  - `owner`: only the owner sees the contents, everyone else sees the count; requires `per player`, the owner of `z(p)` is `p` (`E2011` otherwise);
  - `hidden`: nobody sees the contents, not even an owner; everyone sees the count.
- `ordered: true` makes the zone a sequence with a top and a bottom (decks, piles). Otherwise the zone is unordered (hands, supplies, heaps).
- **Storage, normative.** Every zone instance stores a sequence of component ids. In an ordered zone, position 0 is the top. An unordered zone keeps its ids sorted ascending at all times, so "taking from an unordered zone" always takes the lowest ids, and the result never depends on an implementation's data structures (N-1).
- **Initial contents.** When a game is created, each start zone instance holds its components in ascending id order, lowest id at the top (position 0).

### 7.7 `setup`

```text
setup {
  shuffle box
  deal all from box to pile
}
```

Statements run once, top to bottom, when a game is created, after components are placed in their start zones and counters have their defaults. Triggers fire during setup (section 10.5). `actor` is not available in setup (`E2012`). End conditions are not checked after setup.

### 7.8 `turn`

```text
turn {
  order: seats

  /// Draw, then play.
  step refill { choose: draw_card }
  step play { choose: play_card, pass }
}
```

- `order: seats` is the only order: seat 1, 2, ..., n, then seat 1 again.
- A turn is the current player taking the steps in declaration order. In each step the current player performs exactly one action from the step's `choose` list. After the last step the turn ends, `turns` grows by one and the next seat becomes the current player, starting again at the first step.
- An action may appear in several steps, but at most once in one step, counting `choose` and `otherwise` together (`E2024`). Every name in `choose` and `otherwise` must be an action (`E2004`).
- When a step offers exactly one legal action, the move is forced (the metric "share of forced moves" counts these).
- If the current player has no legal action in the current step, the state is not terminal and has no legal actions. The engine does not skip the step. This is the deadlock the fuzzer looks for (F-1). A game that allows passing must say so with an explicit action, usually as `otherwise:` (below).

**Steps that depend on the state (US-207).** A turn whose shape depends on what the player did (draw a second card only after drawing a first one, choose tickets only after drawing them) is written with three optional properties of a step:

```text
turn {
  order: seats

  /// Draw cards, claim a track or draw tickets. Pass only when
  /// nothing else is possible.
  step main {
    when: turns >= count(players)
    choose: draw_face_up, draw_from_deck, claim_route, draw_tickets
    otherwise: pass
  }

  /// Keep some of the tickets just drawn; in the opening turn, the
  /// tickets dealt in setup.
  step choose_tickets {
    when: count(pending(actor)) > 0
    choose: keep_tickets
  }

  /// Draw again while the turn allows more cards.
  step second_draw {
    when: drawn in 1 to cards_per_draw - 1
    repeat: true
    choose: draw_face_up, draw_from_deck
  }
}
```

- `when:` is a guard: a boolean expression on the state, evaluated each time the engine looks for the next step (section 10.10). A step whose guard is `false` is skipped. A step without `when:` is never skipped, so a v0 turn is unchanged. In the guard, `actor` is the current player: the player who would take the step.
- `repeat: true` lets a step follow itself: after an action in this step, the engine looks for the next step starting with this same step, so the step repeats while its guard holds. A repeating step must have `when:` (`E2047`), otherwise the turn would never end. **Rule for repeating steps:** every action the step offers must change the state its guard reads, towards making the guard `false` (in the sketch, each draw raises `drawn`). A guard that only reads what the step's actions never change (`when: turns >= 1`) repeats the step for ever; an `otherwise: pass` that changes nothing does not belong in a repeating step.
- `otherwise:` names one action that is offered only when no candidate of the `choose` list is legal (section 10.3). It is listed after them. It is the way to write "pass only when you cannot do anything else" without repeating the conditions of every other action in a `require`. The `otherwise` action keeps its own `require` and `cost`.
- The next step is always found from the guards, never named by an action: an action changes the state, and the guards read it. So the turn structure stays in the `turn` section, readable in one place (brief principle 9), and an action that appears in two steps behaves the same in both.
- If no step of a turn can start (every guard is `false` when the turn begins), the operation fails with rule error `E3016`; the engine never skips a player silently.

In the example, `drawn` is a counter: the draw actions add one per card, set it to `cards_per_draw` after a face-up locomotive or when no card can be drawn any more, and a `turn_end` trigger resets it to 0 (section 7.10; the whole sketch is in section 17.2). Nothing names the next step: in the opening turns `main` is skipped and `choose_tickets` starts, after `draw_tickets` the pending tickets make `choose_tickets` next, after a first card `second_draw` follows, and after anything else no guard holds and the turn ends.

### 7.9 `actions`

```text
actions {
  /// Take 1 to max_take stones from one heap.
  action take(which: heap_name, amount: int 1 to max_take) {
    require { count(heap(which)) >= amount }
    effect {
      move amount from heap(which) to taken
    }
  }
}
```

- An action has a name, optional parameters and up to three blocks in fixed order: `require`, `cost`, `effect`. `action flip()` with empty parentheses is `E1034`.
- **Parameters** have finite types. Their ranges are constant expressions. Each combination of parameter values is one candidate action (section 10.3). The total number of combinations of one action must not exceed 65_536 when the game is created (`E2028`).
- **`require`** is a list of boolean expressions, one per line. All must be `true` for the action to be legal. They are evaluated top to bottom and evaluation stops at the first `false`.
- **`cost`** holds statements that must be fully payable for the action to be legal. Allowed statements: `move` in any form and assignments to counters (`E2021` for others, also `do`). The cost runs before the effect. "Payable" is defined in section 10.3: a cost that runs out of components (`E3001`) or pushes a counter out of its range (`E3002`) makes the action illegal instead of failing the game.
- **`effect`** holds any statements. They run after the cost, top to bottom.
- Inside an action, `actor` is the player who performs it.

### 7.10 `triggers`

```text
triggers {
  /// When the draw pile runs out, the discards become a new one.
  trigger reshuffle {
    on: emptied(draw_pile)
    when: count(discard) > 0
    effect {
      move all from discard to draw_pile
      shuffle draw_pile
    }
  }
}
```

- There are two events:
  - `emptied(Z)`: "a statement moved the last component out of zone instance `Z`". `Z` is a zone name, or a zone name with a constant key or with the trigger's own `per` key (`E2038` otherwise, also when `(Z)` is missing: the grammar allows an event without an argument, for `turn_end`).
  - `turn_end` (US-207): "the current player's turn has just ended". It fires once per turn, after `turns` has grown by one and before the next player becomes the current player (section 10.10). `actor` is the player whose turn ended. It takes no argument (`E2009`).
- `when:` is an optional guard, evaluated when the event happens.
- `effect` holds any statements.
- `trigger t per K { ... }` is one trigger instance per value of `K`. Inside its body the name `K` stands for the current key value (`emptied(hand(player))` in a `per player` trigger), by the exception for `per` keys of section 6.2; `K` cannot be used as a type or set there (`E2008`).
- `actor` in a trigger is the actor of the action during which the trigger fired. Evaluating `actor` in a trigger that fires during setup is rule error `E3011`, raised where `actor` is evaluated. A trigger that mentions `actor` only in a branch that does not run during setup does not fail.
- When and in which order triggers fire is defined in section 10.5. Each trigger instance fires at most once per unit of execution, which keeps the language total (D-3).
- An `emptied` trigger is the right tool for "when X runs out, do Y at once". It is not the right tool for a rule that acts on demand, such as Ticket to Ride's "when you must draw from an empty deck, shuffle the discards into a new deck": that trigger would fire as soon as the deck empties, would not see discards added later, and could fire only once in an action that needs two reshuffles. Such a rule is a procedure called where the card is drawn (section 7.15, sketch in section 17.2).
- `turn_end` triggers hold the rules for "at the end of your turn": the last-round check of Ticket to Ride, resetting per-turn counters.

```text
triggers {
  /// A player who ends a turn with two trains or fewer starts the last
  /// round: everyone, that player included, has one more turn.
  trigger last_round {
    on: turn_end
    when: end_turn == 0 and trains_left(actor) <= 2
    effect {
      end_turn = turns + count(players)
    }
  }
}
```

### 7.11 `end`

```text
end {
  /// A player with no cards left loses.
  condition out_of_cards per player {
    when: count(pile(player)) == 0
    outcome: lose(player)
  }

  /// Long games are stopped and count as a draw.
  condition turn_limit {
    when: turns >= max_turns
    outcome: draw
  }
}
```

- The section must contain at least one condition (`E2019`, D-6).
- `condition c per K` is one condition instance per value of `K`, with `K` standing for the key value in its body, by the exception for `per` keys of section 6.2. `K` is `player`, an enum, node, edge or cell type.
- `when:` is a boolean expression. `actor` in it is the player who performed the last action.
- `outcome:` is one of:
  - `win(p)`: player `p` wins, everyone else loses;
  - `lose(p)`: player `p` loses, everyone else shares the win;
  - `draw`: nobody wins or loses;
  - `by_score`: run `scoring.final` and rank the players (section 7.12). Requires a `scoring` section (`E2026`).
- Conditions are checked after every action, in instance order (section 6.4). The first one that holds ends the game (section 10.4).

### 7.12 `scoring`

```text
scoring {
  // One point for every two cards left in hand.
  final {
    for p in players {
      score(p) += count(hand(p)) / 2
    }
  }
  rank_by: score, gems
}
```

- `final` runs once, when a condition with `outcome: by_score` ends the game. It may contain any statement except `move`, `deal`, `shuffle` and `roll` (`E2021`), also inside procedures it calls (section 7.15). Triggers do not fire in `final`.
- `rank_by` lists one or more `per player` counters (`E2025`). Players are ranked by these values compared lexicographically: higher is better on the first counter, ties broken by the second, and so on. Players equal on every listed counter share a rank.

### 7.13 `invariants` (D-10)

```text
invariants {
  /// Setup places every stone, so the supply stays empty.
  invariant supply_empty_after_setup: count(supply) == 0
}
```

- An invariant is a named boolean expression on the state. `actor` is not available (`E2012`).
- Invariants are not part of the game: `apply` does not evaluate them. Tools evaluate them after setup and after every action (the fuzzer, F-3, and control scenarios). A `false` invariant is a violation reported with its name. A rule error while evaluating an invariant is reported as that rule error.

### 7.14 `goals` (D-10)

```text
goals {
  /// Nim has no luck, so a game ends within a few turns.
  goal short_games: median(turns) in 3 to 12

  /// The first player should not have a big edge.
  goal fair_start: win_rate(seat: 1) <= 55%
}
```

- A goal is a named assertion on a metric of a simulation run (G-1). Its shape is in section 4.5: one metric, then a comparison with a value or `in A to B`.
- Values are integers, integer percentages (`55%`) or integer percentage points (`3pp`). Fractions are not supported in v0.
- The vocabulary of metrics, their arguments and units, and the meaning of a goal's result belong to US-409. Until then the v0 validator checks only the syntax and unique names of goals; metric names are not checked. The metric names in the examples are provisional.

### 7.15 `procedures`

The `procedures` section (US-207) comes between `actions` and `triggers` in a file (section 5.1). It names blocks of statements that several places need, so that the same rule is written once (brief principle 7):

```text
procedures {
  /// If the deck is empty, the discards become a new shuffled deck.
  procedure restock_deck {
    if count(train_deck) == 0 and count(discard) > 0 {
      move all from discard to bottom of train_deck
      shuffle train_deck
    }
  }

  /// Draw the top train card into a hand, restocking the deck first.
  procedure draw_card(p: player) {
    do restock_deck
    if count(train_deck) > 0 {
      move 1 from train_deck to hand(p)
    }
  }
}
```

- A procedure has a name, optional parameters of finite types (like an action) and a body of statements. `procedure flip()` with empty parentheses is `E1034`.
- It runs only when a statement `do name(args)` calls it (section 9.9). It is not offered to players, never appears in an action list and has no `require` or `cost`.
- The body sees its parameters, params, counters, zones and tables, and nothing of its caller: `actor` is not available (`E2012`, pass the player as a parameter) and locals of the caller are not visible.
- Procedures do not call themselves, directly or through other procedures (`E2041`). With the `for` loops over finite sets this keeps every unit finite (D-3, section 10.8).
- A procedure may be called wherever its statements would be allowed: not in `cost` (`E2021`), and in `final` only if its body, with the procedures it calls, has no `move`, `deal`, `shuffle` or `roll` (`E2021`).

## 8. Expressions

### 8.1 Evaluation order

- Operands are evaluated left to right. Arguments of a call are evaluated left to right.
- `and` and `or` short-circuit: the right operand is not evaluated when the left one decides the result. This matters, because an expression such as `count(z) > 0 and top(z).rank > 3` must not fail on an empty zone.
- `all(...)` stops at the first `false`, `any(...)` at the first `true`. `sum(...)` evaluates every element.
- Expressions never change the state and never use randomness.

### 8.2 Integer arithmetic (D-4)

All numbers are 64-bit signed integers. There are no fractions anywhere in rules or state.

| Operation | Result | Errors |
|---|---|---|
| `a + b`, `a - b`, `a * b`, `-a` | exact result | `E3003` if the exact result is outside the 64-bit range |
| `a / b` | floor of the exact quotient (rounds towards minus infinity): `7 / 2 == 3`, `-7 / 2 == -4`, `7 / -2 == -4` | `E3004` if `b == 0`; `E3003` for `-9_223_372_036_854_775_808 / -1` |
| `a mod b` | `a - b * (a / b)` with the floor division above, so the result has the sign of `b`: `7 mod 3 == 1`, `-7 mod 3 == 2`, `7 mod -3 == -2` | `E3004` if `b == 0`; never overflows (`x mod -1 == 0`) |

- Overflow is checked after every single operation, so an intermediate overflow is an error even if the final value would fit.
- Overflow is never wrapped and never saturated. Implementations must use checked arithmetic for every rule value. As a consequence the core crates can and should deny `clippy::arithmetic_side_effects` (the open question from the US-001 review): every `+`, `-`, `*`, `/` on rule values goes through checked operations.
- Reference pseudocode for division (truncating `/` and `%` as in Rust, after the error checks):

  ```text
  floor_div(a, b): q = a / b; r = a % b; if r != 0 and (r < 0) != (b < 0) then q = q - 1; return q
  floor_mod(a, b): if b == -1 then return 0; r = a % b; if r != 0 and (r < 0) != (b < 0) then r = r + b; return r
  ```

### 8.3 Comparisons

- `<`, `<=`, `>`, `>=` take two `int`s.
- `==`, `!=` take two values of the same type: `int`, `bool`, one enum, `player`, one node, edge or cell type. Components cannot be compared (`E2008`).
- `e in A to B` is `A <= e and e <= B` with `e` evaluated once; all three are `int`.

### 8.4 Names in expressions

| Name | Meaning |
|---|---|
| a param | its value for this game instance |
| a counter without key | its current value |
| an enum, node or edge value | that value |
| a local | its value |
| `actor` | the player performing the current action (actions, their triggers, end conditions only); in a step's `when:`, the current player; `E2012` elsewhere, also in procedures |
| `turns` | number of completed turns, `int`, 0 after setup |
| `players` | the set of all players (only where a set is expected) |

### 8.5 Functions

| Call | Arguments | Result | Notes |
|---|---|---|---|
| `z`, `z(k)` | zone name, key | zone instance | only where a zone is expected |
| `c`, `c(k)` | counter name, key | `int` | |
| `square(x, y)` | `int`, `int` | cell | for a cell type named `square`; `E3013` out of bounds |
| `count(z)` | zone instance | `int` | number of components in it |
| `count(s)` | set | `int` | number of elements: `count(players)` is the player count; also a filtered set `count(x for x in s if c)` |
| `count(z, p)` | zone instance, component pattern | `int` | number of components in `z` that match `p` (section 8.6) |
| `top(z)` | ordered zone instance | component | the component at position 0; `E3005` if empty; `E2016` for an unordered zone |
| `at(z, i)` | zone instance, `int` | component | the component at position `i`, counted from 1 in storage order (section 8.6); `E3014` unless 1 ≤ i ≤ `count(z)` |
| `x.f` | component, field name | field value | `E2010` if the kinds that can be in the zone do not all have field `f` of one type (section 14.2) |
| `e.a`, `e.b` | edge | node | end nodes |
| `e.f` | edge, field name | field value | edge fields (section 7.5); `E2010` for an unknown field |
| `t(k, ...)` | table name, keys | the table's type | the value of the row for these keys (section 7.4); `E3015` outside the domain |
| `parallel(e)` | edge | set of edges | the other edges of the same type between the same nodes (section 7.5) |
| `connected(x, y, e for e in s if c)` | two nodes, a set of edges | `bool` | section 8.7 |
| `longest_trail(w for e in s if c)` | a weight for each edge of a set of edges | `int` | section 8.7 |
| `c.x`, `c.y` | cell | `int` | coordinates |
| `next(p)` | player | player | next seat: `seat(p) mod n + 1` |
| `seat(p)` | player | `int` | 1 to n |
| `min(a, b)`, `max(a, b)` | `int`, `int` | `int` | |
| `neighbors(x)` | node or cell | set | section 7.5 |
| `adjacent(x, y)` | two nodes or two cells | `bool` | section 7.5 |
| `all(e for x in s)` | `bool` body | `bool` | `true` for an empty set |
| `any(e for x in s)` | `bool` body | `bool` | `false` for an empty set |
| `sum(e for x in s)` | `int` body | `int` | 0 for an empty set; each addition checked |

Sets for `for`, comprehensions and `count(s)`: `players`; the name of an enum, node, edge or cell type; a range `A to B`; `neighbors(x)`; `parallel(e)`; a zone instance (US-207), whose elements are its components in storage order, taken once when the set is evaluated (moving a component inside the loop does not change the iteration). Nothing else is a set (`E2008`): in particular `bool` and `player` are not, and all players are written `players`.

**Filters (US-207).** Every comprehension may end with `if c`: the element is used only when `c` is `true`. `sum(r.length for r in track if claimed_by(r) == seat(p))` is the total length a player has claimed. The elements are visited in set order; for each visited element the filter is evaluated first, and the body only when the filter is `true`. `all` and `any` still stop at the first body that decides the result (section 8.1), so they may not visit every element; `count`, `sum`, filtered sets and the graph functions visit every element. The form `x for x in s if c`, whose body is its own variable, is a *filtered set*: it may stand where `count(...)` and the graph functions expect a set. In `count`, the filter is required (`count(s)` already counts a whole set, one way per thing); a filtered set whose body is not its variable is `E2009`.

Calling a function with the wrong number or kind of arguments is `E2009`. An unknown function name is `E2002`.

### 8.6 Component patterns and positions (US-207)

A **component pattern** names a component kind and, optionally, one value per field, in field order: `train_card(face)`, `playing_card(14, spades)`, `stone`. Syntactically it is a name or a call; it is a pattern only in two places, `move N p from A to B` (section 9.1) and the second argument of `count(z, p)`. It is not a value and cannot be stored in a `let`.

- A component *matches* `k` when its kind is `k`, and `k(v1, ..., vn)` when, in addition, its fields equal `v1, ..., vn`. The values are expressions of the field types (`E2008`), evaluated left to right when the statement or call runs. A pattern with some but not all fields is `E2009`. A name that is not a token or card kind is `E2040`.
- `count(hand(p), train_card(red))` is the number of matching components in the zone instance.
- A pattern that gives every field of a card, or names a token, matches only components of one face. Such a pattern makes `move N` from an unordered zone unambiguous (section 9.1): the copies it may take all look alike.

A **position** counts the components of a zone instance from 1 in storage order (section 7.6): from the top in an ordered zone, by ascending id in an unordered one. By the id rule of section 7.4, ascending id in an unordered zone is the face order that observations show (section 10.7), so position i is the i-th face a player sees. `at(z, 1)` of an ordered zone is `top(z)`.

- `at(pending(actor), 2)` is the second ticket of `pending(actor)`. `i` outside 1 to `count(z)` is rule error `E3014`, even in a `require`, like `top` of an empty zone: guard it with `count(z) >= i and ...` (section 8.1).
- `at` works on ordered and unordered zones: it names one component explicitly, so it is never ambiguous.
- The component it returns can be read (`at(pending(p), 1).points`) or moved with `move x to z` (section 9.8).

### 8.7 Graph functions (US-207)

Two functions answer questions about a part of a graph: the edges of one edge type that pass a filter, usually the edges one player has claimed. Both are built into the language, not taken from a registry of Rust functions (decision 3 of the PRD): they are general graph queries with a short exact definition below, the engine and the reference implementation must compute the same value, and the registry is planned with US-706, which also has to settle naming, purity and versioning of such functions.

```text
connected(t.a, t.b, r for r in track if claimed_by(r) == seat(p))
longest_trail(r.length for r in track if claimed_by(r) == seat(p))
```

In both, the last argument is always a comprehension over `s`, a set of edges of one edge type (`E2008` otherwise): an edge type name or `parallel(e)`, optionally filtered by `if c` (`r for r in track` takes every edge). In `connected` its body is its own variable (`E2009` otherwise); in `longest_trail` its body is the weight. The *subgraph* has every node of the graph of that edge type and, as edges, the elements of `s` that pass the filter. Parallel edges in the subgraph are separate edges.

- `connected(x, y, e for e in s if c)` is `true` when some path in the subgraph leads from node `x` to node `y`, and `true` when `x == y`. `x` and `y` must be nodes of the graph (`E2008`).
- `longest_trail(w for e in s if c)` is the largest total weight of a *trail* in the subgraph: a sequence of pairwise different edges e1, ..., ek (k ≥ 0) with nodes v0, ..., vk such that ei joins v(i-1) and vi. Nodes may repeat, edges may not. The weight of an edge is the body `w`, an `int` evaluated once per edge that passes the filter, in set order; a negative weight is rule error `E3017`. The empty trail weighs 0, so the result is 0 when no edge passes.
- The value is defined, the algorithm is not: any algorithm that computes this value is correct. A depth-first search from every node, marking used edges, is enough for a player's network in Ticket to Ride (at most 45 edges). In the worst case the work grows exponentially with the number of edges; that is a concern for speed (N-2), not for totality, because the number of trails is finite.
- Step budget (section 10.8): each element of `s` counts one step when it is visited, like `sum`, and the call itself counts one more step after all elements, whatever the algorithm does. So with a negative weight `E3017` is raised at that element, before the call's own step; with too few steps left, `E3006` is raised at the first element or at the call that would exceed the budget.

Examples on the four towns of section 7.5, with `claimed` the edges that pass the filter:

| `claimed` | `connected(ashford, corrin, ...)` | `longest_trail(r.length ...)` |
|---|---|---|
| none | `false` | 0 |
| `ashford_bramble` | `false` | 2 |
| `ashford_bramble`, `bramble_corrin` | `true` | 3 |
| `ashford_bramble`, `bramble_corrin`, `bramble_corrin_2` | `true` | 4 |
| all four | `true` | 7 |

In the third row the trail `ashford`, `bramble`, `corrin` weighs 2 + 1. In the fourth, the trail `ashford`, `bramble`, `corrin`, `bramble` uses both edges between `bramble` and `corrin`: 2 + 1 + 1. In the last, no trail uses all four edges (four nodes have an odd number of edges); the best is `ashford`, `bramble`, `corrin`, `dunmore`: 2 + 1 + 4 = 7.

## 9. Statements

Primitive statements are `move` (in all its forms: sections 9.1 and 9.8), `deal`, `shuffle`, `let` (with or without `roll`) and assignments. `if`, `for` and `do` are compound. Triggers are checked after each primitive statement (section 10.5).

### 9.1 `move`

```text
move amount from heap(which) to taken
move 1 from pile(p) to battle(p)
move all from battle(p) to bottom of pile(actor)
```

- `move N from A to B` evaluates `N` (an `int`), then `A`, then `B`. `move all from A to B` uses N = the number of components in `A` when the statement starts.
- N < 0 is rule error `E3010`. N greater than the count of `A` is rule error `E3001` (in a `cost`: the action is illegal).
- The statement moves N components **one at a time**. Each single move takes:
  - from an ordered `A`: the component at position 0 (the top);
  - from an unordered `A`: the component with the lowest id;

  and puts it:
  - into an ordered `B`: at position 0 (on top), or at the end (the bottom) with `to bottom of B`;
  - into an unordered `B`: at its place in ascending id order.

  So `move 3 from deck to discard` between two ordered zones reverses the three cards, as when dealing them one by one onto a pile, and `move 3 from deck to bottom of discard` keeps their order.
- `to bottom of` an unordered zone is `E2016`.
- `A` and `B` may be the same instance. The one-at-a-time rule then defines the result (for example, `move 1 from deck to bottom of deck` puts the top card at the bottom).
- **Ambiguity rule (N-1).** `move N` (not `all`) from an unordered zone that can hold distinguishable components is `E2015`: the engine would silently choose which components move. The same holds for `deal N` and `deal all` (section 9.2), because the deal decides which player gets which component. Components are distinguishable when the zone can hold more than one kind, or one `card` kind (which has fields). Which kinds a zone can hold is defined in section 14.2. Nim's heaps hold only `stone` tokens, so `move amount from heap(which) to taken` is fine. The ways out are an ordered zone, a component pattern of one face (below), or a position (section 9.8).

**With a pattern (US-207).**

```text
move (route.length - locomotives) train_card(face) from hand(actor) to discard
move 1 train_card(face) from market to hand(actor)
move all train_card(locomotive) from market to discard
```

- `move N p from A to B` moves N components that match the pattern `p` (section 8.6). By convention an amount that is more than a number or a name is written in parentheses before a pattern, so that it is clear where it ends: `move (route.length - locomotives) train_card(face) ...`. Order of evaluation: `N`, the values of `p`, `A`, `B`. `move all p from A to B` uses N = the number of matching components in `A` when the statement starts.
- Each single move takes the first matching component in the storage order of `A`: the matching component nearest the top of an ordered `A`, the matching component with the lowest id of an unordered `A`. It is put into `B` as above.
- Fewer than N matching components is `E3001` (in a `cost`: the action is illegal), so `cost { move 2 train_card(red) from hand(actor) to discard }` is legal exactly when the hand holds two red cards.
- From an unordered `A`, `move N p` (not `all`) is `E2015` unless `p` matches one face: a token kind, or a card kind with every field given. Then all components it can take look alike, and which copy moves is not observable.

### 9.2 `deal`

```text
deal all from box to pile
deal hand_size from deck to hand
```

- The target is the name of a `per player` zone `z`, without a key (`E2022`).
- The source must not be an instance of `z` (`E2039`, checked statically on the zone name). `deal all from pile(1) to pile` has no clear meaning, and with one player it would never end.
- The source follows the ambiguity rule of section 9.1: an unordered source that can hold distinguishable components is `E2015`.
- `deal N from A to z`: N is evaluated first; N < 0 is `E3010`. Then, before any component moves, N × n (computed exactly) is compared with the count of `A`; if it is larger, the statement fails with `E3001` and moves nothing. Otherwise it deals N rounds. Each round gives one component to each player, seats 1 to n in order: one single move (as in `move`) from `A` to `z(p)`.
- `deal all from A to z`: the number of single moves is the count of `A` when the statement starts, as in `move all`. Single move number i (from 0) goes to seat `i mod n + 1`, so seats 1, 2, ..., n, 1, 2, ... The first seats may get one more component than the last ones. It never fails for lack of components.
- Deal always starts at seat 1, whoever the current player is.
- For triggers (section 10.5) the whole `deal` is one primitive statement: `A` is emptied at most once.

### 9.3 `shuffle`

`shuffle z` puts the components of the ordered zone instance `z` in a random order with the algorithm of section 11.4. Shuffling an unordered zone is `E2016`. Shuffling a zone with 0 or 1 components draws nothing from the generator.

### 9.4 `let` and `roll`

```text
let mine = top(battle(actor)).rank
let die = roll 1 to 6
```

- `let x = e` evaluates `e` and binds it to the immutable local `x` (section 6.2). `e` may be of any value type, including a component.
- `let x = roll A to B` draws a uniformly random integer from A to B inclusive with the algorithm of section 11.3 and binds it. A > B is rule error `E3009`. `roll` exists only in this form, so randomness never hides inside an expression (D-2).

### 9.5 Assignment

```text
score(actor) += 3
trains(actor) -= r.length
round = 0
```

- The target is a counter instance (`E2020` otherwise). The key is evaluated first, then the right side.
- `c = e` sets the value; `c += e` and `c -= e` compute `c + e` or `c - e` (checked, `E3003`).
- The new value must be in the counter's range, else rule error `E3002`.

### 9.6 `if`

```text
if mine > theirs {
  move all from battle(p) to bottom of pile(actor)
} else if theirs > mine {
  move all from battle(p) to bottom of pile(next(actor))
} else {
  move all from battle(p) to bottom of pile(p)
}
```

Conditions are evaluated in order. The first `true` branch runs; if none, the `else` block runs if present. Conditions in `if` are for branches of an effect; conditions for legality belong in `require` (brief pitfall 18).

### 9.7 `for`

```text
for p in players {
  move 1 from pile(p) to battle(p)
}
```

`for x in s` evaluates the set `s` once, then runs the body for each element in canonical order (section 6.4). The body cannot change the set. There is no `while`, no `break` and no recursion.

### 9.8 Moving one component (US-207)

```text
move at(pending(actor), 3) to tickets(actor)
move at(hand(actor), 1) to bottom of discard
```

- `move x to B` and `move x to bottom of B` move the one component `x`. `x` is evaluated first, then `B`. The component leaves the zone instance it is in when the statement runs, and goes into `B` like a single move of section 9.1.
- `x` is `top(z)`, `at(z, i)`, the variable of a `for` loop over a zone, or a local bound by `let` to one of these (`E2046` otherwise), so the validator knows which zone it comes from (section 14.2).
- If `x` has moved since it was bound, it moves from wherever it is now. If it is already in `B`, it is taken out and put back by the same rule (on top, at the bottom, or at its place by id). For triggers (section 10.5), the zone it leaves is the one that may become empty.
- Positions shift when a component leaves an unordered zone. The idiom that does not depend on the order of the moves binds the components first and moves them afterwards:

  ```text
  let first = at(pending(actor), 1)
  let second = at(pending(actor), 2)
  move second to tickets(actor)
  move first to tickets(actor)
  ```

  `let` keeps the component, not its position, so the moves can come in any order. When some positions may be empty (a `require` allows fewer components), `at` must not be evaluated for them (`E3014`): then move inside `if` and from the highest position down, as `keep_tickets` in the sketch (section 17.2) does.

### 9.9 `do`

```text
do refill_market
do draw_card(actor)
```

- `do name(args)` runs the procedure `name` (section 7.15). Arguments are evaluated left to right, must match the parameter types (`E2008`, `E2009`) and are bound to the parameters; an `int` outside the parameter's range is rule error `E3015`. Then the body runs, top to bottom, in the same unit of execution as the caller.
- `do` is a compound statement like `if`: triggers are checked after each primitive statement inside the body (section 10.5), not after the `do`.
- `do name` without parentheses calls a procedure without parameters; `do name()` is `E1034`, as `procedure name()` is.

## 10. Execution model

The engine is a pure state machine (E-1). This section defines it so that the engine (US-106) and the reference implementation (US-202) compute the same thing.

### 10.1 State

The logical state of a game instance is:

| Part | Content |
|---|---|
| rules | the validated game (immutable, shared between states) |
| params | the value of every param (defaults and overrides) |
| player count | n |
| zones | for each zone instance, the sequence of component ids (section 7.6) |
| counters | for each counter instance, its value |
| current player | a seat |
| current step | an index into the `turn` steps |
| turns | number of completed turns |
| rules generator | the state of the rules random stream (section 11) |
| outcome | none, or the outcome once the game is over (section 12.3) |

Nothing else is state. In particular, which triggers fired is not state: it is reset for every unit of execution. The binary and JSON encodings of the state and its hash belong to US-107 and US-108; they must cover exactly these parts.

### 10.2 Creating a game

`new_game(rules, player_count, seed, overrides) -> state | error`:

1. Check the player count (`E2037`) and the overrides (`E2035`, `E2036`). Fix the param values.
2. Evaluate the constant expressions of section 6.5, in declaration order, and check the instance limits: ranges and defaults, including bounds beyond ±(2^53 − 1) (`E2014`), copies (`E2034`), number of components (`E2033`), size of action domains (`E2028`), grid sizes (`E2032`), at most 1_048_576 cells per grid (`E2048`), at most 1_048_576 zone instances and at most 1_048_576 counter instances (`E2049`). The last two limits keep a huge `width`, `height` or `per` domain from exhausting memory; the corpus games stay far below them. Constant expressions use the arithmetic of section 8.2, so they can fail with `E3003` (overflow) or `E3004` (division by zero), for example `copies: total / groups` after an override `groups = 0`. `new_game` then returns that code with the location of the expression; no new code is needed, because the failure is the same arithmetic failure as during play.
3. Assign component ids (section 7.4) and fill the start zones (section 7.6). Set every counter to its default.
4. Seed the rules generator from `seed` (section 11.2). Set current player to seat 1, current step to the first step, turns to 0, outcome to none.
5. Run `setup` (section 7.7) as one unit of execution, with triggers. A rule error here fails `new_game`.
6. Start the first turn (section 10.10): the current step becomes the first step whose `when` holds for seat 1, evaluated on the state after setup; `E3016` if there is none. Without guards this is the first step, as before.

### 10.3 Legal actions

`legal_actions(state, player) -> list of actions | rule error`:

1. If the game is over, or `player` is not the current player, the result is empty.
2. Otherwise, for each action name in the current step's `choose` list, in list order, and for each combination of its parameter values in canonical order (section 6.4), the candidate is legal when:
   1. every `require` condition is `true` (evaluated in order, stopping at the first `false`), and
   2. the `cost` is payable: the cost statements, run on a copy of the state as in `apply` (including triggers they fire), finish without `E3001` or `E3002` raised by a statement of the cost block itself.
3. If no candidate of the `choose` list is legal and the step has `otherwise: a` (section 7.8), the candidates of `a` are checked in the same way, in canonical order, and the legal ones are the result.
4. The result is the list of legal candidates in that order. This order is part of the contract: bots choose by index into it (B-7), and the differential test relies on it.

Any other rule error while checking a candidate (overflow, division by zero, `top` of an empty zone, any error inside a trigger, the step budget) is returned as the result of `legal_actions`. Checking legality never changes the state. Randomness used by a trigger during the cost check affects only the discarded copy.

Example: Nim with default params in its first turn offers, in this order, `take(which: left, amount: 1)`, `take(which: left, amount: 2)`, `take(which: left, amount: 3)`, `take(which: middle, amount: 1)`, ..., `take(which: right, amount: 3)`: nine actions.

### 10.4 Applying an action

`apply(state, action) -> state | rule error`:

1. If the game is over: `E3008`. If the action is malformed (unknown name, missing, extra or ill-typed arguments, see section 12.1): `E3012`. If it is not in `legal_actions(state, action.player)`: `E3007`; this includes a well-formed action of a seat outside 1 to n, or of a seat that is not the current player. Legality is checked for this candidate only, with the rules of section 10.3 (the current step's `choose` list, or its `otherwise` action when no candidate of the list is legal, then `require` and the cost on a copy), as one unit of execution; the other candidates are not evaluated, so a rule error that only another candidate would raise does not stop `apply`. Implementations must check it this way, so that the engine and the reference implementation fail on the same actions.
2. Run the `cost` statements, then the `effect` statements, as one unit of execution with triggers (section 10.5). `actor` is `action.player`.
3. Advance the turn (section 10.10). Without step guards this is: if the current step is the last step, `turns` grows by one, the current player becomes the next seat and the current step becomes the first one; otherwise the current step becomes the next one.
4. Check end conditions in instance order. The first one whose `when` holds ends the game: if its outcome is `by_score`, run `scoring.final` (in the same unit, without triggers), then set the outcome (section 12.3). If none holds and step 3 started a turn that cannot start, fail with `E3016` (section 10.10).
5. Return the new state.

If any step fails with a rule error, `apply` returns the error with its context (section 10.9) and the input state is unchanged. No partly applied state is ever visible.

### 10.5 Triggers

A **unit of execution** is: the whole `setup`, with the start of the first turn; one `apply` (cost, effect, the advance of the turn with its step guards and `turn_end` triggers, end conditions and `final`); one legality check of one candidate; one evaluation of one invariant. Each unit has its own set of fired trigger instances, empty at the start.

After each primitive statement S completes, in any block of a unit except `final` (including statements inside trigger effects), the engine:

1. Collects the trigger instances, in instance order (section 6.4), whose event happened during S: for `emptied(Z)`, the zone instance `Z` held at least one component before S and none after S.
2. For each collected instance in that order: if it has already fired in this unit, skip it; otherwise evaluate its `when` guard (if any) now; if it is `true` (or absent), mark the instance as fired and run its effect immediately, depth-first. Statements inside that effect check triggers in the same way.
3. Then the statement after S runs.

A trigger whose guard is `false` is not marked and may fire later in the same unit. Because each instance fires at most once per unit, a chain of triggers is at most as long as the number of trigger instances. That can be thousands (a trigger `per` cell of a large grid), so an implementation must run a chain of any such length without failing for lack of stack (N-8): it keeps the pending statements of the interrupted blocks on an explicit stack of its own instead of nesting calls, as the engine does. A chain has no other limit than the step budget (section 10.8).

`turn_end` triggers (US-207) are collected once, at the end of a turn (section 10.10, step 2b): all `turn_end` instances, in instance order. Each is then handled as in step 2 above, with the same set of fired instances, so a trigger that already fired in this unit is skipped. Their effects check `emptied` triggers after each primitive statement as usual.

### 10.6 Outcome

The outcome records the name of the condition that ended the game, its key (for a `per` condition) and a rank for every seat (rank 1 is best):

| Outcome | Ranks |
|---|---|
| `win(p)` | `p` has rank 1, every other player rank 2 |
| `lose(p)` | `p` has rank 2, every other player rank 1 |
| `draw` | every player rank 1 |
| `by_score` | rank of `p` = 1 + the number of players whose `rank_by` values are lexicographically greater than those of `p` (competition ranking: 1, 2, 2, 4) |

`is_terminal(state)` is `true` exactly when the outcome is set. `outcome(state)` returns it, or none.

### 10.7 Observations (E-5)

`observation(state, player)` is the part of the state that `player` sees at the table. Its data shape is in section 12.2. Rules:

- Every zone instance shows its count.
- A zone instance shows its components when it is `public`, or `owner` and owned by `player`. Otherwise its components are hidden.
- Shown components are given by face, never by id. An ordered zone lists them from the top. An unordered zone lists them in its storage order, ascending id. By the id rule of section 7.4 this is the *face order*: kind declaration order, then, within a kind, its faces in their order (field values in canonical order, first field slowest, or the row order of `faces`, section 7.4), so the list is the same whichever copies the zone holds.
- All counters, params, the player count, the current player, the current step, `turns` and the outcome are shown.
- The rules generator state is never shown.

Two states that differ only in what `player` cannot see give equal observations (US-109).

### 10.8 Totality and the step budget (D-3)

The language is total by construction: loops run over finite sets, there are no user functions and no recursion (procedures and tables never reach themselves, `E2041`), and triggers fire at most once per instance per unit. Every unit therefore ends. A repeating step (section 7.8) repeats across actions, not inside one unit, so it cannot make a unit endless; a step that repeats for ever is a game that never ends, which the fuzzer reports (F-1). As a guard against very large finite loops (`for i in 1 to 1_000_000_000`), every unit has a **step budget** of 1_000_000 steps. A step is counted for:

- each primitive statement executed,
- each `do` (the call itself; the statements of the body count on their own),
- each iteration of a `for` body,
- each element visited by `all`, `any`, `sum`, a filtered set or a graph function, whether or not it passes the filter (`all` and `any` stop visiting at the first deciding body, section 8.5),
- each call of `connected` or `longest_trail`, once, after its elements,
- each trigger firing.

A step is counted when it is about to start: before the statement executes, before the procedure body, loop body or comprehension element runs, before the filter of a comprehension element, before the graph function computes its value (after its elements), before the trigger effect runs. Evaluating a step guard, a table call or `at` counts nothing beyond the comprehensions inside it.

Two limits lie outside the language and belong to the tools that drive games:

- A repeating step (section 7.8) can keep a game in one turn: `turns` does not grow while it repeats. The fuzzer and the simulator (US-301, US-401) must therefore limit the number of actions of a game, not only its turns, and report a game that hits that limit as one that does not end (F-1).
- The step budget does not count the work inside `longest_trail`, which may grow exponentially with the number of edges in the subgraph (section 8.7). A Ticket to Ride network is small enough, but the performance measurement (US-205) and the fuzzer's built-in invariants (US-301) should watch the time per action, so that a game with a dense network is noticed. The step that would be number 1_000_001 of the unit is not started; the unit stops at that point with rule error `E3006`, located at the statement, loop, comprehension or trigger that would have taken the step. Both implementations must count the same way, so a budget error happens at the same point in both.

### 10.9 Rule errors (E-8)

A rule error ends the operation, never the process. It carries:

- the code (`E3xxx`, section 15.3) and a message,
- the location in the DSL of the statement or expression that failed,
- the operation (`new_game`, `legal_actions`, `apply`, invariant name) and the action being applied, if any,
- the state before the operation, so the failure can be replayed.

The engine API returns rule errors as values. The details of the error type are US-111's.

### 10.10 Turn flow (US-207)

This section defines step 3 of `apply` (section 10.4) and step 6 of `new_game` (section 10.2). Let the steps of `turn` be s1, ..., sk in declaration order. A step *holds* when it has no `when:` or its `when:` is `true`, evaluated now, on the current state, with `actor` bound to the current player.

1. **Next step in the turn.** After an action taken in step si, the candidates are si itself if si has `repeat: true`, then si+1, ..., sk, in this order. The first candidate that holds becomes the current step; the current player does not change, `turns` does not grow, and `apply` continues with its step 4.
2. **End of the turn.** If no candidate holds, the turn of the current player p ends:
   1. `turns` grows by one;
   2. the `turn_end` triggers fire (section 10.5), with `actor` = p;
   3. the current player becomes the next seat (`next(p)`).
3. **Start of a turn.** The current step becomes the first of s1, ..., sk that holds for the new current player. If none holds, the current step becomes s1 and the turn *cannot start*.

The end conditions (step 4 of `apply`) are checked after this. If one holds, the game is over and a turn that cannot start is no error. If none holds and the turn cannot start, `apply` fails with `E3016`. In `new_game`, which checks no end conditions, a first turn that cannot start is `E3016` at once. So a game that ends at the end of a turn never fails because no step of the next turn would hold, and the current step of the final state is the one the next turn would have started with, as in a game without guards.

Guards are evaluated in this order and only as far as needed: the first candidate that holds ends the search. A rule error in a guard fails the operation like any rule error of the unit. Guards never change the state.

For a turn without `when:` and `repeat:` the steps follow one another and the turn ends after the last one, exactly as in v0: Nim and War are unchanged.

## 11. Randomness

Randomness exists only in `shuffle` and `roll` (D-2), and only on the rules generator stored in the state. Bots and tools use other streams of the same master seed, so a bot's choices never change the rules' random numbers.

### 11.1 Generator

The generator is **xoshiro256\*\*** (Blackman and Vigna, 2018), with 64-bit output, seeded with **SplitMix64**. Reasons: small (four 64-bit words of state, which is cheap to copy for MCTS, E-6), fast, of good statistical quality, fully specified by short integer-only code that is easy to reproduce in an independent implementation and in WASM. All operations below are on unsigned 64-bit integers, with wrapping multiplication and addition.

```text
splitmix64_next(s):
  s = s + 0x9E3779B97F4A7C15
  return mix64(s)

mix64(z):
  z = (z xor (z >> 30)) * 0xBF58476D1CE4E5B9
  z = (z xor (z >> 27)) * 0x94D049BB133111EB
  return z xor (z >> 31)

xoshiro_next(s0, s1, s2, s3):
  result = rotl(s1 * 5, 7) * 9
  t = s1 << 17
  s2 = s2 xor s0
  s3 = s3 xor s1
  s1 = s1 xor s2
  s0 = s0 xor s3
  s2 = s2 xor t
  s3 = rotl(s3, 45)
  return result
```

`rotl(x, k)` rotates left by k bits. Implementations must implement these functions directly, or check any library they use against the vectors in section 11.5.

### 11.2 Seeds and streams

- A master seed is an unsigned 64-bit integer. In JSON it is written as a decimal string, because JSON numbers are exact only up to 2^53.
- Stream `k` (an unsigned 64-bit integer) of master seed `S` starts from the stream seed `S xor mix64(k)`. Its four state words are the first four outputs of SplitMix64 started from the stream seed. (Four consecutive SplitMix64 outputs are never all zero, so the state is valid.)
- Stream 0 is the **rules stream**. Since `mix64(0) == 0`, its stream seed is `S` itself. It is the only stream the engine uses.
- Other stream numbers are assigned by the stories that use them (US-311 for bots, US-303 for fuzzer strategies). They must not use stream 0.

### 11.3 Uniform integers and `roll`

`uniform(k)` returns an integer from 0 to k − 1 for 1 ≤ k ≤ 2^64 − 1, without bias, by rejection:

```text
uniform(k):
  threshold = (2^64 - k) mod k          (in u64: k.wrapping_neg() % k)
  loop:
    x = xoshiro_next()
    if x >= threshold: return x mod k
```

`uniform(1)` still draws one number. `roll A to B` with A ≤ B returns `A + uniform(B - A + 1)`, where `B - A + 1` is computed exactly (it fits in u64 except for the full 64-bit range, which is rule error `E3009`).

### 11.4 `shuffle`

Fisher–Yates, from the bottom up, on the zone's sequence `s[0..n-1]` (position 0 is the top):

```text
for i from n - 1 down to 1:
  j = uniform(i + 1)
  swap s[i] and s[j]
```

A zone with n ≤ 1 draws nothing.

### 11.5 Test vectors

Computed with an independent script from the definitions above. Implementations (US-107, US-202) must reproduce them in tests.

| Input | Expected |
|---|---|
| SplitMix64 from 1234567, first 5 outputs | 6457827717110365317, 3203168211198807973, 9817491932198370423, 4593380528125082431, 16408922859458223821 |
| rules stream of seed 0: state words | 0xe220a8397b1dcdaf, 0x6e789e6aa1b965f4, 0x06c45d188009454f, 0xf88bb8a8724c81ec |
| rules stream of seed 0, first 5 outputs | 11091344671253066420, 13793997310169335082, 1900383378846508768, 7684712102626143532, 13521403990117723737 |
| rules stream of seed 42, first 5 outputs | 1546998764402558742, 6990951692964543102, 12544586762248559009, 17057574109182124193, 18295552978065317476 |
| `mix64(1)` | 6238072747940578789 (0x5692161d100b05e5) |
| stream 1 of seed 42, first 3 outputs | 7284982534971705589, 4309365612182931655, 10355837192019320926 |
| shuffle of `[0, 1, ..., 9]`, rules stream of seed 42 | `[7, 3, 8, 9, 5, 6, 4, 1, 0, 2]` |
| ten times `roll 1 to 6`, rules stream of seed 7 | 1, 3, 1, 5, 3, 6, 5, 5, 5, 2 |
| War (`games/war/war.rsm`, default params), seed 42, after setup | 26 cards in each pile; top of `pile(1)` is the `playing_card` with rank 14 and suit `clubs` (id 48), top of `pile(2)` is rank 2, `hearts` (id 2) |
| War, seed 1, playing the only legal action until the end | game ends after 234 turns by `out_of_cards` with key 1: ranks `[2, 1]` |
| War, seed 0 and seed 42, same | game ends after 2000 turns by `turn_limit`: ranks `[1, 1]` |

## 12. Actions, observations and outcomes as data

These shapes are shared by the engine, the reference implementation, replays (US-108) and bots. Object keys are written in the order shown; readers must not depend on key order.

### 12.1 Actions

```json
{"player": 1, "action": "take", "args": {"which": "left", "amount": 2}}
```

- `player`: the seat performing the action.
- `action`: the action name.
- `args`: one key per parameter, in declaration order; `{}` for an action without parameters. All parameters must be present and no others (`E3012`).
- Values: `int` as a JSON number; `bool` as `true`/`false`; enum, node and edge values as their name in a string; `player` as the seat number; a cell as `{"x": 3, "y": 1}`.

The canonical text form of an action, used in logs, replays and reports, is the name followed by its arguments in declaration order: `take(which: left, amount: 2)`, `flip`. Values are written as in the JSON form, except that enum, node and edge values have no quotes and a cell is `(x, y)`: `place(spot: (3, 1))`. A log line puts the seat in front: `seat 1: take(which: left, amount: 2)`.

An `int` argument outside the range of its parameter type (for example `amount: 7` when the type is `int 1 to max_take` with `max_take = 3`) is malformed, `E3012`, like an argument of the wrong type: the range is part of the type. A well-formed action whose `require` is false or whose cost cannot be paid in this state is `E3007`, and so is a well-formed action of a seat outside 1 to n: the seat is not part of the action's type.

Two actions are equal when player, name and all arguments are equal.

### 12.2 Observations

```json
{
  "player": 1,
  "player_count": 2,
  "current_player": 1,
  "step": "main",
  "turns": 0,
  "params": {"left_size": 3, "middle_size": 4, "right_size": 5, "max_take": 3},
  "zones": [
    {"zone": "supply", "key": null, "count": 0, "components": []},
    {"zone": "heap", "key": "left", "count": 3, "components": [
      {"kind": "stone", "fields": {}}, {"kind": "stone", "fields": {}}, {"kind": "stone", "fields": {}}
    ]}
  ],
  "counters": [],
  "outcome": null
}
```

The example is Nim after setup, seen by seat 1, abridged: `heap(middle)`, `heap(right)` and `taken` follow in the real observation. In War, `pile(2)` seen by seat 1 is `{"zone": "pile", "key": 2, "count": 26, "components": null}`.

- `zones` lists every zone instance in instance order. `key` is the key in the action value encoding, or `null`. `components` is the list of faces (section 10.7), or `null` when hidden.
- A face is `{"kind": <kind name>, "fields": {<field>: <value>, ...}}`, fields in declaration order.
- `counters` lists every counter instance in instance order, for example `{"counter": "score", "key": 1, "value": 0}`.
- `outcome` is `null` or the object of section 12.3.

### 12.3 Outcomes

```json
{"condition": "out_of_cards", "key": 1, "ranks": [2, 1]}
```

`ranks[i]` is the rank of seat `i + 1`. `key` is `null` for a condition without `per`.

### 12.4 API

The API is language neutral here; US-106 defines the Rust signatures.

| Function | Result |
|---|---|
| `new_game(rules, player_count, seed, overrides)` | state, or error (`E2xxx` instance checks, `E3xxx` in setup) |
| `legal_actions(state, player)` | list of actions in canonical order, or rule error |
| `apply(state, action)` | new state, or rule error |
| `observation(state, player)` | observation |
| `is_terminal(state)` | bool |
| `outcome(state)` | outcome or none |
| `check_invariants(state)` | names of violated invariants in declaration order, or rule error |

## 13. Canonical AST in JSON

The canonical form of a game is its AST in JSON (D-5). The text syntax is its readable form. US-102 writes the JSON Schema to `crates/rs-dsl/schema/ast.schema.json`; it must follow the structure below, and any change of field names is a change of this spec (section 19).

### 13.1 Principles

- Every AST node is a JSON object. Nodes of a closed family (expressions, statements, declarations inside a section) carry a discriminator `"node"` with a fixed `snake_case` string.
- Lists keep source order. Every field of a node is always present: an optional part is `null`, `[]` or `{}`, never missing, so consumers never test for presence (as in the US-004 envelope). The only objects with variable keys are maps: `property_trivia`, `section_trivia`, and action `args` (section 12.1). A map holds exactly the keys it needs.
- Names are strings. Integers are JSON numbers (literals are limited to 2^53 − 1, section 3.8). Strings and doc texts are JSON strings after unescaping.
- The AST is syntactic: names are not resolved. `heap(which)` is a call node whether `heap` is a zone, a counter or a function; the validator resolves it.
- Every node may carry `"span": {"line", "column", "end_line", "end_column"}` (1-based, end exclusive, columns in Unicode scalar values). The parser writes it on every object except the root, maps and trivia entries: declarations and sections from their keyword to the closing `}`, statements, expressions, types, fields, zone refs, `@assume` entries and the other small objects of section 13.3. A reader must accept an AST without spans. Two ASTs are **equal** when they are equal after removing every `span`. This is the equality in `parse(format(x)) == parse(x)` (US-103).
- **Depth.** The nesting limit of section 4.4 bounds the JSON too: the JSON of every AST the parser accepts is at most 90 levels of objects and arrays deep (nested `if`s are the deepest, 4 levels of JSON each). A reader that accepts 128 levels, the default limit of serde_json, reads every such AST; a reader must not need more than that, and a tool that writes an AST by other means than the parser keeps to the same limit. The engine reads such ASTs too: when it compiles the rules it rejects an AST with more than 128 nested blocks and expressions (each statement and each expression node counts one level) with `E1038`, so that its recursive reading of expressions stays within a 1 MiB stack; every AST within the limit of section 4.4 is far below it.

**Trivia.** Everything the formatter needs to reproduce a canonical file byte for byte is in the AST and part of equality. A *trivia object* has these fields:

| Field | Content |
|---|---|
| `assume` | list of `{"id", "text"}`, the `@assume` lines above the item |
| `comments` | list of `//` comments on the lines directly above the item (after its doc comment and annotations are taken out); each entry is the text after `//`, verbatim, without a final `\r` (section 3.1) |
| `trailing_comment` | text after `//` of a comment at the end of the item's first line, or `null`; for an item that opens a multi-line block, the comment after its `{` |
| `blank_line_before` | `true` if one or more blank lines separate the item from the item before it; always `false` for the first item of a block and for sections (see below). An empty `require` block without trivia is not in the AST (section 13.3), so it is not an item here: the block after it is the first item |
| `end_comments` | only for items that open a block: `//` comments after the last item of the block, before `}` |

Where trivia live:

- **Declarations, statements and `require` conditions** are nodes and carry the trivia fields themselves, declarations also `doc` (string or `null`). Declarations whose body is a block (`token`, `card`, `graph`, `edge` types, `grid`, `zone`, `step`, `action`, `trigger`, `condition`, and `table` and `procedure` of section 13.4) and `for` carry `end_comments`; `enum` and `node` take a name list, not a block, so comments inside it follow the list rule below. Every branch of an `if`, the first one included, and its `else` carry the `end_comments` of their own block in their branch object; the `if` node itself has none, and its `trailing_comment` is the comment after the first `{`. An `edge_item` is a declaration (section 4.2), so each edge is a node `{"node": "edge", ...}` with `doc` and trivia.
- **Properties and sub-blocks** (`title:`, `count:`, `copies:`, `start:`, `visibility:`, `ordered:`, `order:`, `when:`, `repeat:`, `choose:`, `otherwise:`, `on:`, `outcome:`, `rank_by:`, `width:`, `height:`, `cell`, and the blocks `require`, `cost`, `effect`, `final`, `faces`) are not nodes. Their trivia go into the map `property_trivia` of the node that owns the block, keyed by the property key or the block keyword. An entry has the trivia fields, and `end_comments` only for the blocks `require`, `cost`, `effect`, `final` and `faces`. The map has an entry only for an item whose trivia are not all empty (empty lists, `null`, `false`), so it is usually `{}`. The owners are `game`, `players`, `token`, `card`, `grid`, `zone`, `turn`, `step`, `action`, `trigger`, `condition` and `scoring`. In Nim, the `@assume A1` above `choose:` is in the step: `{"node": "step", "name": "main", "choose": ["take"], ..., "property_trivia": {"choose": {"assume": [{"id": "A1", "text": "A player may not pass. The rules never mention passing."}], "comments": [], "trailing_comment": null, "blank_line_before": false}}}`.
- **Sections.** Trivia around a section header (comments above `params {`, a trailing comment after `{`, comments before its closing `}`) go into the root map `section_trivia`, keyed by the section keyword, with entries like `property_trivia` plus `end_comments`. The `doc` and `assume` of `game` stay in the `game` node.
- **The file.** `header_comments` holds the `//` comments above `dsl 0`, `header_trailing_comment` a comment after it on the same line, and the root `end_comments` the comments after the last section.
- **Comments inside a list or parentheses** (between enum values, card fields, action parameters, names of `choose:` or `rank_by:`, inside a parenthesised expression) have no position of their own. The parser appends them, in order, to the `comments` of the item that contains the list, and the formatter writes them above that item. So `parse(format(x)) == parse(x)` still holds; only their position changes. The same holds for the other comments without a position of their own: a comment after the closing `}` of a multi-line item (`}  // done`), and a comment after the `{` of an `else if` or `else` go to the `comments` of the item, a section included.
- The formatter writes no blank line after `{` and always one between sections, so the parser sets `blank_line_before` to `false` for the first item of every block and for every section, whatever the source has; otherwise `parse(format(x)) == parse(x)` would fail for a file that is not canonical.

For a file in canonical form (section 3.10), `format(parse(x)) == x` byte for byte. The corpus files are in canonical form.

### 13.2 Root

```json
{
  "dsl": 0,
  "header_comments": [],
  "header_trailing_comment": null,
  "section_trivia": {},
  "game": {"name": "nim", "title": "Nim", "doc": "Nim, normal play. ...", "assume": [], "property_trivia": {}},
  "params": [],
  "players": {"min": 2, "max": 2, "property_trivia": {}},
  "components": [],
  "board": [],
  "zones": [],
  "setup": [],
  "turn": {"order": "seats", "steps": [], "property_trivia": {}},
  "actions": [],
  "procedures": [],
  "triggers": [],
  "end": [],
  "scoring": null,
  "invariants": [],
  "goals": [],
  "end_comments": []
}
```

An absent optional section is `[]` (or `null` for `scoring`). The parser does not check that required sections are present (that is `E2001`, section 14), so an absent `game`, `players` or `turn` is `null` too. For a single `count: 2`, `min` and `max` are both 2. A `scoring` section is `{"final": <list of statements> | null, "rank_by": <list of counter names>, "property_trivia": {}}`; `turn` is `{"order", "steps", "property_trivia"}`.

### 13.3 Nodes

Declarations (each also carries `doc`, the trivia fields of section 13.1 and `span`; `end_comments` when it opens a block; `property_trivia` when it is one of the owners listed in section 13.1):

| `node` | Fields |
|---|---|
| `param` | `name`, `type` (`{"node": "int_type", "min": <expr>, "max": <expr>}` or `{"node": "bool_type"}`), `default` (expr) |
| `enum` | `name`, `values` (list of names) |
| `token` | `name`, `copies` (expr or `null`), `start` (zone ref) |
| `card` | `name`, `fields` (list of `{"name", "type"}`), `copies`, `start`, `faces` (list of `face` rows, or `null` without `faces`; section 13.4) |
| `counter` | `name`, `per` (name or `null`), `min`, `max`, `default` (exprs) |
| `graph` | `name`, `nodes` (list of `{"node": "node_type", "name", "values"}`), `edges` (list of `{"node": "edge_type", "name", "fields", "edges"}`; the edge rows are `edge` nodes of section 13.4); node types, edge types and edges are declarations with `doc` and trivia, edge types also `end_comments` |
| `grid` | `name`, `cell`, `width`, `height` |
| `zone` | `name`, `per`, `visibility` (name), `ordered` (bool) |
| `step` | `name`, `when` (expr or `null`), `repeat` (bool), `choose` (list of names), `otherwise` (name or `null`) |
| `action` | `name`, `params` (list of `{"name", "type"}`), `require` (list of exprs, each with trivia), `cost` (list of statements or `null`), `effect` (list or `null`) |
| `trigger` | `name`, `per`, `on` (`{"event": "emptied", "zone": <zone ref>}` or `{"event": "turn_end", "zone": null}`), `when` (expr or `null`), `effect` |
| `condition` | `name`, `per`, `when`, `outcome` (`{"kind": "win" \| "lose" \| "draw" \| "by_score", "player": <expr> \| null}`) |
| `invariant` | `name`, `expr` |
| `goal` | `name`, `metric` (`{"name", "args": [{"name": <name or null>, "value": <goal value or name or null>}]}`), `op` (`">="`, ..., or `"in"`), `value`, `min`, `max`. Goal values are `{"value": <int>, "unit": null \| "percent" \| "pp"}`. All three fields are always present: with a comparison `value` is set and `min`, `max` are `null`; with `in`, `value` is `null` and `min`, `max` are set |

Types: `{"node": "int_type", "min", "max"}`, `{"node": "bool_type"}`, `{"node": "named_type", "name"}`. Zone refs: `{"zone": <name>, "key": <expr> | null}`. `@assume` entries: `{"id", "text"}`.

The parser is syntactic in names that the grammar reads as `IDENT`: `visibility`, `order`, the event of `on:` and the kind of `outcome:` are any names in the AST, and the validator (US-104) checks them.

Statements:

| `node` | Fields |
|---|---|
| `move` | `amount` (expr or `"all"`), `pattern` (expr: a `name` or `call` node, or `null`), `from` (zone ref), `to` (zone ref), `bottom` (bool) |
| `deal` | `amount`, `from`, `to` (zone name) |
| `shuffle` | `zone` |
| `let` | `name`, `value` (expr) |
| `let_roll` | `name`, `min`, `max` |
| `assign` | `target` (`{"name", "key"}`), `op` (`"="`, `"+="`, `"-="`), `value` |
| `if` | `branches` (list of `{"cond", "body", "end_comments"}`, the first one included), `else` (`{"body", "end_comments"}` or `null`) |
| `for` | `var`, `over` (set expr), `body` |

Expressions:

| `node` | Fields |
|---|---|
| `int` | `value` |
| `bool` | `value` |
| `name` | `name` (includes `players`, `actor`, `turns`) |
| `call` | `callee`, `args` |
| `comprehension` | `callee` (`"all"`, `"any"`, `"sum"`, `"count"`, `"connected"`, `"longest_trail"`), `args` (the arguments before it, usually `[]`), `body`, `var`, `over`, `filter` (expr or `null`) |
| `attr` | `object`, `attr` |
| `unary` | `op` (`"-"`, `"not"`), `operand` |
| `binary` | `op` (`"or"`, `"and"`, `"=="`, `"!="`, `"<"`, `"<="`, `">"`, `">="`, `"+"`, `"-"`, `"*"`, `"/"`, `"mod"`), `left`, `right` |
| `in_range` | `value`, `min`, `max` |
| `range` | `min`, `max` (set expressions only) |
| `paren` | `expr` (kept so the formatter reproduces parentheses) |

Example, the `take` action of Nim (spans and all trivia fields omitted):

```json
{
  "node": "action", "name": "take",
  "params": [
    {"name": "which", "type": {"node": "named_type", "name": "heap_name"}},
    {"name": "amount", "type": {"node": "int_type",
      "min": {"node": "int", "value": 1}, "max": {"node": "name", "name": "max_take"}}}
  ],
  "require": [
    {"node": "binary", "op": ">=",
     "left": {"node": "call", "callee": "count", "args": [
       {"node": "call", "callee": "heap", "args": [{"node": "name", "name": "which"}]}]},
     "right": {"node": "name", "name": "amount"}}
  ],
  "cost": null,
  "effect": [
    {"node": "move", "amount": {"node": "name", "name": "amount"},
     "pattern": null,
     "from": {"zone": "heap", "key": {"node": "name", "name": "which"}},
     "to": {"zone": "taken", "key": null}, "bottom": false}
  ]
}
```

### 13.4 Nodes of the extensions (US-207)

New declarations (with `doc`, trivia, `span`, `end_comments`):

| `node` | Fields |
|---|---|
| `table` | `name`, `params` (list of `{"name", "type"}`), `type`, `rows` (list of `row` nodes) |
| `procedure` | `name`, `params` (list of `{"name", "type"}`), `body` (list of statements) |

`procedure` nodes are in the root list `procedures`, `table` nodes in `components`.

New rows, which are nodes with the trivia fields but without `doc`:

| `node` | Fields |
|---|---|
| `face` | `values` (list of exprs), in the card's `faces` |
| `row` | `keys` (list of exprs: `int`, `unary` minus, `bool` or `name` nodes), `value` (expr), in a table's `rows` |
| `edge` | `name`, `a`, `b` (names), `values` (list of exprs, `[]` for an edge type without fields); an edge row is a declaration, so it also has `doc` |

The edge row replaces the object `{"name", "a", "b"}` of US-101, which had no place for its doc comment and trivia although section 4.2 counts `edge_item` as a declaration. An `edge_type` node has `fields` (`[]` when it has none).

New statements:

| `node` | Fields |
|---|---|
| `move_one` | `component` (expr), `to` (zone ref), `bottom` (bool) |
| `do` | `procedure` (name), `args` (list of exprs) |

A call whose last argument is a comprehension is a `comprehension` node whose `callee` is the function and whose `args` are the arguments before it: `connected(t.a, t.b, r for r in track if c)` is `{"node": "comprehension", "callee": "connected", "args": [<t.a>, <t.b>], "body": {"node": "name", "name": "r"}, "var": "r", "over": {"node": "name", "name": "track"}, "filter": <c>}`.

For a file without the new constructs, every new field has its empty value (`null`, `false`, `[]`), so the AST of Nim and War gains only these fields: `pattern` in `move`, `when`, `repeat`, `otherwise` in `step`, `args` and `filter` in `comprehension`, `faces` in `card`, and the root list `procedures`. Their meaning is unchanged.

## 14. Static validation

US-104 implements these checks (D-6). Every check reports a code from section 15, a location, and help with a fix where one exists (D-7). Validation runs on the AST without params; checks that need param values run again at `new_game` (section 10.2). The checks of game creation (`E2014` for evaluated ranges and defaults, `E2028`, `E2032`, `E2033`, `E2034`) also run in validation, with the default params and once for every player count that `players` allows, so that `check` reports them before a game runs; the diagnostic then has the note `with default params and <n> players`. Validator and engine share one evaluator of constant expressions (`rs_dsl::consteval`). A name that cannot be resolved (`E2002` - `E2005`) switches off the analyses of the whole file (`E2017`, `E2018`, `W2102`), which would otherwise report its consequences. An empty section written over two lines and an absent one have equal ASTs (section 13.2) and the formatter removes empty sections, so validation does not tell them apart: `actions` without any action is `E2001`, `end` without any condition is `E2019`, whether the section is written empty or missing; only the place and the wording of the diagnostic use the source.

### 14.1 Checks

| Area | Check | Code |
|---|---|---|
| Structure | required sections present | `E2001` |
| Names | every name refers to a declaration of the right kind: generic, zones, actions, types | `E2002`, `E2003`, `E2004`, `E2005` |
| Names | no duplicate or predeclared names; no shadowing, except the `per` keys of section 6.2 | `E2006`, `E2007` |
| Types | operators, functions, conditions (`require`, `when`, `if`, invariants must be `bool`), assignments, outcome arguments (`player`), `rank_by` | `E2008`, `E2009`, `E2025` |
| Types | field access on components (section 14.2) | `E2010` |
| Zones | `owner` only with `per player` | `E2011` |
| Zones | every zone has a source: some component starts in it, or some `move` or `deal` puts components into it (D-6 "zones without source") | `E2017` |
| Zones | `top`, `shuffle`, `bottom of` need an ordered zone | `E2016` |
| Zones | no ambiguous `move` or `deal` from an unordered zone (sections 9.1, 9.2) | `E2015` |
| Zones | `deal` targets a `per player` zone and does not deal from an instance of it; `start` is a fixed non-player instance; `emptied` takes a fixed instance | `E2022`, `E2039`, `E2023`, `E2038` |
| Players | `actor` only in actions, triggers and end conditions | `E2012` |
| Constants | constant positions hold constant expressions; ranges non-empty; defaults in range; bounds within ±(2^53 − 1) | `E2013`, `E2014` |
| Blocks | allowed statements in `cost` and `final` | `E2021` |
| Assignments | target is a counter | `E2020` |
| Turn | `choose` names are actions, each once per step | `E2004`, `E2024` |
| Reachability | every action appears in some step's `choose` (D-6 "unreachable actions") | `E2018` |
| Reachability | a `require` condition that is a constant `false` with default params | `W2103` |
| End | at least one condition (D-6 "no end condition"); `by_score` needs `scoring` | `E2019`, `E2026` |
| Board | edges join two different nodes of their graph; grid sizes ≥ 1 | `E2031`, `E2032` |
| `per` keys | finite key types only | `E2027` |
| Players | valid `count` | `E2029` |
| Assumptions | unique ids; every `@assume` reported | `E2030`, `W2101` |
| Hygiene | params, zones, enums, counters, tables and procedures that nothing uses. Component kinds are not checked: most kinds are never named in an expression (only patterns name them), so every kind would look unused | `W2102` |
| Patterns (US-207) | a pattern names a token or card kind, with no field or every field | `E2040`, `E2009` |
| Patterns | `move N p` from an unordered zone only with a pattern of one face | `E2015` |
| Procedures | no recursion through procedures or tables; not called in `cost`; in `final` only without `move`, `deal`, `shuffle`, `roll`; no `actor` | `E2041`, `E2021`, `E2012` |
| Tables | rows cover the domain once, in canonical order; keys are literals; values constant and in range | `E2042`, `E2043`, `E2013`, `E2014` |
| Rows | `faces`, edge and table rows have one value per field or parameter; no two equal faces | `E2043`, `E2044` |
| Board | edge fields are not called `a` or `b` | `E2045` |
| Statements | `move x to z` moves a component taken from a known zone | `E2046` |
| Turn | `otherwise` names an action not already in the step; a repeating step has `when:`; guards are `bool` | `E2004`, `E2024`, `E2047`, `E2008` |
| Graph functions | a set of edges of one edge type; nodes of its graph; `int` weights | `E2008`, `E2009` |

### 14.2 What a zone can hold

Several checks need to know which component kinds can ever be in a zone. It is computed per zone declaration (all instances together) as the smallest sets that satisfy:

- every kind whose `start` is an instance of zone `z` is in `kinds(z)`;
- for every `move ... from A to B` and `deal ... from A to B` anywhere in the file (procedures included), `kinds(A)` is included in `kinds(B)`; with a pattern of kind `k` (`move N k(...) from A to B`), only `kinds(A) ∩ {k}` is;
- for every `move x to B`, `kinds(Z)` is included in `kinds(B)`, where `Z` is the zone `x` comes from (section 9.8).

A `move` of any form into a zone also counts as a source of that zone for `E2017`.

`x.f` with `x = top(z)`, `x = at(z, i)` or `x` a loop variable over `z` (or a local bound to one of these) is valid when `kinds(z)` is not empty and every kind in it has field `f`, all of the same type. A zone is *distinguishable* (section 9.1) when `kinds(z)` has more than one kind or contains a `card` kind.

## 15. Diagnostic codes

Codes follow the ranges of the US-004 brief. A code never changes meaning; a removed code is never reused. US-102, US-104 and US-111 may add codes within their ranges and must add them to this table in the same branch. Messages start lowercase, have no final period and put names in backticks. The exit code for every `E1xxx` and `E2xxx` from `check` is 3 (`invalid`). Text written by the tool (messages, labels, notes, help) is ASCII, so the help lines use `<=`, not `≤`.

### 15.1 Syntax (`E1xxx`, parser)

The help texts are the typical `= help:` lines (US-004 format). Where the fix depends on the input, the implementation fills in the names; a help in angle brackets is a template.

| Code | Meaning | Typical help |
|---|---|---|
| `E1001` | unsupported DSL version | change the header to `dsl 0` or upgrade rulesmith |
| `E1002` | missing DSL version header | add `dsl 0` as the first line |
| `E1003` | unexpected character, or invalid UTF-8 | remove the character; save the file as UTF-8 |
| `E1004` | unterminated string | close the string on the same line |
| `E1005` | invalid escape in a string | use `\"`, `\\` or `\n` |
| `E1006` | invalid integer literal (leading zero, misplaced `_`, letters after digits) | write a plain integer such as `10` or `10_000` |
| `E1007` | integer literal too large | use a number up to 9_007_199_254_740_991 |
| `E1008` | fraction or exponent | rules use integers only: scale the value, for example points times 10 |
| `E1009` | uppercase letter or leading `_` in a name | write `<name in snake_case>`, for example `train_card` |
| `E1010` | unexpected token (expected ..., found ...) | insert <expected> before <found>, or remove <found>; for `{}` put `}` on its own line or remove the empty block |
| `E1011` | `{` must be on the same line as its header | move `{` to the end of the previous line |
| `E1012` | `=` in a condition | replace `=` with `==` |
| `E1013` | `&&`, `\|\|` or `!` | use `and`, `or`, `not` |
| `E1014` | `;` is not used | remove the `;`, a new line ends the item |
| `E1015` | `elif`, `elseif`, `elsif`, or `else` on a new line | for `elif`: write `else if`; for `else` on a new line: put `else` on the line of the `}` before it, as `} else {` |
| `E1016` | `and` and `or` mixed without parentheses | add parentheses: `(a and b) or c` |
| `E1017` | chained comparison | split it with `and`: `a < b and b < c` |
| `E1018` | keyword used as a name | pick another name, for example `<name>_zone` |
| `E1019` | non-ASCII character in a name | use English ASCII names; Polish text belongs in comments and labels |
| `E1020` | `..` is not a range | write `A to B` |
| `E1021` | `%` as remainder, or percent or `pp` outside `goals` | for `%` between two numbers: use `mod`; for `55%` or `3pp` in rules: rules use integers, percentages belong in `goals` |
| `E1022` | section out of order | move `<section>` above `<section>` |
| `E1023` | duplicate section | merge the two `<section>` sections into one |
| `E1024` | unknown section | use one of: game, params, players, components, board, zones, setup, turn, actions, procedures, triggers, end, scoring, invariants, goals |
| `E1025` | duplicate property | remove one of the two `<key>` lines |
| `E1026` | unknown property for this block | this block takes: <keys of the block>; did you mean `<closest key>`? |
| `E1027` | missing required property (for example `visibility`) | add `visibility: public`, `owner` or `hidden` |
| `E1028` | block item out of order (for example `cost` before `require`) | move `<item>` above `<item>`; the order is <order of section 5.2> |
| `E1029` | malformed `@assume`, or `@assume` not directly above an item | write `@assume A1 "text"` directly above the line it is about |
| `E1030` | unknown annotation | the only annotation is `@assume`; use `//` for notes |
| `E1031` | doc comment not followed by a declaration, or after code | use `//`, or move the `///` lines directly above a declaration; after code: use `//` for a comment after code |
| `E1032` | block comments are not supported | use `//` on each line |
| `E1033` | `roll` inside an expression | write `let x = roll A to B` on its own line and use `x` |
| `E1034` | empty parentheses after an action or procedure name, also in `do` | remove `()` |
| `E1035` | more than one item on a line, or code after `dsl 0` | put each item on its own line |
| `E1036` | text in an expression | use an enum value |
| `E1037` | name longer than 64 characters | shorten the name |
| `E1038` | blocks or expressions nested more than 20 levels deep (section 4.4) | simplify the nesting |
| `E1039` | component pattern after the source zone | write the pattern before `from`: `move 2 train_card(red) from hand(actor) to discard` |
| `E1040` | a statement that is only a name or a call | call a procedure with `do <name>`; change a counter with `=`, `+=` or `-=` |
| `E1041` | `while`, `loop`, `break` or `continue` | loop over a finite set with `for x in 1 to N` and test the condition with `if` |
| `E1042` | a construct of DSL 0 that this version of rulesmith does not read yet | rewrite this part without <construct>, or use a newer rulesmith; the note names the section of this spec. Until US-208 the parser reads the constructs of US-207 (`table`, `faces`, `procedures`, `do`, `when:`, `repeat:` and `otherwise:` in a step, patterns in `move`, `move <component> to`, filters and arguments before a comprehension, `turn_end`) only to report this code |

### 15.2 Validation (`E2xxx`, `W2xxx`)

| Code | Meaning | Typical help |
|---|---|---|
| `E2001` | missing required section | add the section; `end` needs at least one `condition` |
| `E2002` | unknown name | did you mean `<closest name>`? (declared at line <n>); without a close name: declare `<name>` as a param or a counter, or fix the name |
| `E2003` | unknown zone | did you mean `<closest zone>`? (declared at line <n>); without a close name: declare `zone <name>` in `zones`, or use one of: <zones, when there are at most 8> |
| `E2004` | unknown action | declare `action <name>` in `actions`, or fix the name in `choose` or `otherwise` |
| `E2005` | unknown type | use `int A to B`, `bool`, `player` or a declared enum, node, edge or cell type |
| `E2006` | duplicate name, or a predeclared name declared again | for two declarations: rename one of them, all names of a game share one namespace (declared at line <n>); for a predeclared name: `<name>` is a name of the language, pick another one, for example `<name>_<kind>` (`card_count`, `seat_number`) |
| `E2007` | local name hides another name | pick another name for the local, for example `<name>_n` |
| `E2008` | type mismatch | <expected type> expected here, found <found type>; for an `int` where a condition belongs (`when`, `require`, `if`, an invariant): compare the number, for example `<expression> > 0` |
| `E2009` | wrong arguments or key | for a zone or counter: write `<zone>(<key>)` for a zone with `per`, `<zone>` without; for a pattern: give every field of `<kind>` or none, `<kind>(<fields>)`; for `count` or `connected` over a filtered set: write the variable as the body, `x for x in <set> if <condition>`; for `count(x for x in s)` without `if`: write `count(s)`; for `on: turn_end(...)`: write `on: turn_end` without an argument; for any other call or `do`: `<name>` takes <parameters> |
| `E2010` | unknown or ambiguous field | for a component: use a field that every component kind in `<zone>` has: <fields>; for an edge: `<edge type>` has the fields `a`, `b`, <fields> |
| `E2011` | `owner` visibility without `per player` | add `per player` to the zone, or use `public` or `hidden`; for a zone with another `per` key: use `public` or `hidden`, or declare the zone `per player` |
| `E2012` | `actor` is not available here | loop over `players`, or move the rule into an action, a trigger or an end condition; in a procedure, pass the player as a parameter |
| `E2013` | not a constant expression | use only literals, params, `count(players)` and arithmetic here |
| `E2014` | empty range, default outside its range, or a bound beyond ±(2^53 − 1) | make the range `A to B` with A <= B and put the default inside it |
| `E2015` | ambiguous move or deal from an unordered zone | make `<zone>` `ordered: true`, or use `all`; the engine must not choose components |
| `E2016` | operation needs an ordered zone | change `ordered: false` to `ordered: true` in zone `<zone>` (line <n>); without `ordered` in the zone: add `ordered: true` to zone `<zone>` (line <n>) |
| `E2017` | zone has no source | give a component `start: <zone>`, move components into it, or remove the zone |
| `E2018` | action is never offered in any step | add `<action>` to the `choose:` of a step, or remove the action |
| `E2019` | no end condition | add a `condition` with `when:` and `outcome:` to `end` |
| `E2020` | assignment target is not a counter | declare a `counter`, or use `let` for a local value |
| `E2021` | statement not allowed in this block | `cost` takes only `move` and counter assignments; `final` takes no `move`, `deal`, `shuffle` or `roll` |
| `E2022` | `deal` target is not a `per player` zone | deal to a `per player` zone, or use `move` |
| `E2023` | invalid `start` zone | start in a zone without `per player` and `deal` from it in `setup` |
| `E2024` | action listed twice in one step | remove the second `<action>` |
| `E2025` | `rank_by` entry is not a `per player` counter | list counters declared as `counter <name> per player` |
| `E2026` | `by_score` without `scoring` | add a `scoring` section with `rank_by:` |
| `E2027` | invalid `per` key type | use `player`, an enum, a node, edge or cell type |
| `E2028` | action has too many parameter combinations | narrow the parameter ranges (at most 65_536 combinations), or split the action |
| `E2029` | invalid player count | write `count: N` or `count: A to B` with 1 <= A <= B <= 64 |
| `E2030` | duplicate assumption id | give the new assumption the next unused number |
| `E2031` | invalid edge | join two different nodes of this graph |
| `E2032` | invalid grid size | use `width` and `height` of at least 1 |
| `E2033` | too many components | use at most 1_048_576 components |
| `E2034` | negative `copies` | make `copies` 0 or more for these params |
| `E2035` | unknown parameter in override | did you mean `<closest param>`? |
| `E2036` | parameter override of the wrong type or out of range | use a value in `<type of the param>` |
| `E2037` | player count not allowed by `players` | use a player count in `<count range>` |
| `E2038` | `emptied` needs a fixed zone instance | name a zone, a zone with a constant key, or a zone keyed by the trigger's `per` key: `on: emptied(<zone>)` |
| `E2039` | `deal` source is an instance of its target zone | deal from a zone without `per player`, such as a deck |
| `E2040` | not a component kind in a pattern | name a `token` or `card` kind, with one value per field or none |
| `E2041` | a procedure or table reaches itself | for a procedure: `<name>` calls itself through <chain>; write the repetition as `for x in 1 to N` inside one procedure; for a table: a row of `<name>` uses `<name>`; write the value out |
| `E2042` | table rows do not cover the domain once in canonical order | add, remove or move the row for `<keys>`; rows follow the order of the parameter types |
| `E2043` | a row has the wrong number of values | write <n> values, one per field or parameter, in declaration order |
| `E2044` | two `faces` rows with the same values | remove one row and use `copies:` for several copies of a face |
| `E2045` | edge field named `a` or `b` | `a` and `b` are the end nodes of an edge; rename the field |
| `E2046` | `move x to z` with a component of unknown origin | `x` must be `top(z)`, `at(z, i)`, the variable of a `for` loop over a zone, or a local bound by `let` to one of these; to move a number of components write `move N from <zone> to <zone>` (`from` is missing) |
| `E2047` | repeating step without `when:` | add `when:` with the condition under which the step repeats, or remove `repeat: true` |
| `E2048` | grid with more than 1_048_576 cells | make `width` × `height` at most 1_048_576 for these params |
| `E2049` | more than 1_048_576 zone instances or counter instances | use fewer or smaller `per` domains for these params |
| `W2101` | unresolved assumption | delete this line to confirm it, or change the rule below it |
| `W2102` | unused declaration | use `<name>` or remove it |
| `W2103` | condition is always false, the action can never be legal | check the condition and the param defaults |

### 15.3 Rule errors (`E3xxx`, engine)

Rule errors carry the context of section 10.9 instead of a help line: what failed, where in the DSL, during which action.

| Code | Meaning |
|---|---|
| `E3001` | not enough components to move |
| `E3002` | counter value outside its range |
| `E3003` | integer overflow |
| `E3004` | division or remainder by zero |
| `E3005` | `top` of an empty zone |
| `E3006` | step budget exceeded |
| `E3007` | action is not legal in this state |
| `E3008` | the game is already over |
| `E3009` | `roll` with an empty or too large range |
| `E3010` | negative amount in `move` or `deal` |
| `E3011` | `actor` is undefined: trigger fired during setup |
| `E3012` | malformed action |
| `E3013` | grid cell out of bounds |
| `E3014` | position outside the zone in `at` |
| `E3015` | value outside the type of a table or procedure parameter |
| `E3016` | no step of the turn can start |
| `E3017` | negative weight in `longest_trail` |

## 16. Contract for the differential test

The engine runs the DSL file of Ticket to Ride (US-201). The reference implementation (US-202) is written without seeing the engine or that file. The differential test (US-203) drives both with the same seed and the same list of actions in the format of section 12.1, and compares scores, claimed routes and game length. For that to work:

1. Both use the rules stream of section 11, the uniform and shuffle algorithms exactly, and nothing else for randomness.
2. Both start from the same initial order of components. With the DSL, the order follows from component ids (section 7.4) and start zones (section 7.6). The shared rules description used by US-201 and US-202 must therefore fix the component list in id order (kinds, field order and value order, copies) and the setup sequence (which zone is shuffled when, how much is dealt), so that the reference can rebuild it.
3. Both list legal actions in the canonical order of section 10.3. The shared description must fix the action names, parameter names, parameter order and value order, so a bot that picks index i picks the same action in both.
4. Both use the same move semantics: one component at a time, position 0 is the top, unordered zones in ascending id order (sections 7.6, 9.1, 9.2).
5. Both apply the turn and end rules of section 10.4: turn advance before end conditions, conditions in declaration order, first match wins.

The constructs added by US-207 have one meaning each for the differential test:

6. Patterns, positions and zone sets follow storage order (sections 8.6, 9.1, 9.8): a pattern takes the matching component nearest the top, or with the lowest id; `at(z, i)` counts from 1 in storage order; a loop over a zone sees the components it held when the loop started.
7. The turn advances by the guards of section 10.10, in declaration order, with `repeat` and `otherwise` as defined there and in section 10.3. The end of a turn is, in this order: `turns` grows, `turn_end` triggers fire (actor: the player whose turn ended), the next seat becomes current, its first step that holds becomes current (s1 if none); then end conditions are checked, and only if the game goes on is a turn without a step `E3016`.
8. A procedure runs its statements in order, in the unit of its caller; randomness inside it comes only from `shuffle` and `roll` on the rules stream. A rule that shuffles on demand (the lazy reshuffle of Ticket to Ride) is a procedure, not an `emptied` trigger, because the trigger fires at another moment and at most once per unit (section 7.10).
9. `connected` and `longest_trail` are defined by value (section 8.7); the algorithm is free. Their step cost is fixed by section 10.8, so a budget error happens at the same point in both.
10. Tables, edge fields and `faces` are data of the rules, not state: they never appear in observations except through the faces of components (section 10.7).

The War vectors in section 11.5 are a small version of this test that US-112 can run.

## 17. Examples

The corpus files are full examples in canonical form, and they are the examples the translator sees (T-10):

- [`games/nim/nim.rsm`](../games/nim/nim.rsm): params, an enum used as a zone key, identical tokens, unordered public zones, setup, a step with a single action and an `@assume`, an action with parameters and `require`, a comprehension in an end condition, an invariant and goals.
- [`games/war/war.rsm`](../games/war/war.rsm): cards as combinations of fields, hidden ordered zones, `shuffle` and `deal`, `for`, `let`, `top(...).rank`, `if`/`else if`/`else` with `@assume` inside an effect, a `per player` end condition, a turn limit as a draw, `sum` in an invariant and a goal in percentage points.
- [`games/rail-sketch/rail_sketch.rsm`](../games/rail-sketch/rail_sketch.rsm), quoted in section 17.2: a route-building game in the style of Ticket to Ride on an invented map, with the constructs of US-207. It is an example, not a corpus game: the full game is US-201, and its data belong to the private corpus (decision 6 of the PRD), so the sketch invents its towns, tracks, tickets and numbers.

Notes that a reader of the examples may want:

- Nim: 12 stones start in `supply` with ids 0 to 11. Setup moves the lowest ids first: `heap(left)` gets 0 to 2, `heap(middle)` 3 to 6, `heap(right)` 7 to 11. Stones are identical, so this is not observable. The first turn offers 9 actions (section 10.3).
- War: `battle` zones are ordered so that `top(battle(p))` is defined. The first card of `box` goes to seat 1, the second to seat 2, and so on, each on top of the pile, so seat 1's pile ends with the 51st card of the shuffled box (position 50) on top. The goal metric `skill_share` is provisional until US-409.

How the examples were checked against this spec: section 17.1 lists each construct and the rule it follows.

### 17.1 Conformance of the examples

| Construct in the example | Rule |
|---|---|
| `dsl 0` on line 1 | 3.2 |
| `///` directly above each declaration, never above statements or properties | 3.4 |
| `@assume A1` above the `choose` property (Nim) and above a `for` statement (War); ids unique per file | 3.5 |
| sections in the order game, params, players, components, zones, setup, turn, actions, end, invariants, goals | 5.1 |
| `game` and `players` multi-line (sections), `zone supply { visibility: public }`, `step main { choose: flip }`, `card ... { start: box }`, `require { ... }` one-line, all statement blocks multi-line | 3.10 |
| `param x: int 1 to 20 = 3` with literal bounds and default | 7.2 |
| `copies: left_size + middle_size + right_size`: constant expression over params | 6.5 |
| `zone heap per heap_name`, `heap(left)`: enum key, constant key in setup | 7.6 |
| `move amount from heap(which) to taken`: unordered source that holds only `stone` tokens | 9.1, 14.2 |
| `deal all from box to pile`: unkeyed `per player` target | 9.2 |
| `top(battle(actor)).rank`: ordered zone, `kinds(battle) = {playing_card}` with field `rank` | 8.5, 14.2 |
| `all(count(heap(h)) == 0 for h in heap_name)`, `sum(count(pile(p)) for p in players) == 52` | 8.5 |
| `condition out_of_cards per player` with `player` as the key value, `outcome: lose(player)` | 7.11 |
| `turns >= max_turns` with `turns` counted before end conditions | 10.4 |
| `win_rate(seat: 1) >= 95%`, `median(turns) in 3 to 12`, `skill_share <= 2pp` | 4.5 |
| every zone has a source: `supply`, `box` via `start`; `heap`, `taken`, `pile`, `battle` via `move`/`deal` | 14.1 |
| all top-level names unique, for example War's zone `battle` and action `flip`; `per player` keys follow the exception for `per` keys | 6.1, 6.2 |
| every action is in a step | 14.1 |

### 17.2 Sketch: a route-building game (US-207)

[`games/rail-sketch/rail_sketch.rsm`](../games/rail-sketch/rail_sketch.rsm), quoted here whole; the checks of `tests/spec` keep the two identical. Its turn has three steps chosen by guards (section 7.8): the opening turns choose tickets, an ordinary turn draws cards, claims a track or draws tickets, and a second card follows only a first one. The market is refilled by procedures (section 7.15), which also reshuffle the discards when a card must be drawn from an empty deck; tracks are an edge table; tickets are cards with listed faces; the final scoring uses `connected` and `longest_trail` (section 8.7). Its towns, tracks, tickets and numbers are invented; every number a designer may tune is a param.

```text
dsl 0

/// A route-building game on an invented map, in the style of Ticket to
/// Ride. Draw train cards, claim tracks with cards of one color, and
/// connect the towns on your tickets. Abridged: two players, four towns.
game rail_sketch {
  title: "Rail sketch"
}

params {
  /// Train cards a player may draw in one turn.
  param cards_per_draw: int 1 to 5 = 2

  /// Face-up train cards in the market.
  param market_size: int 1 to 9 = 5

  /// Trains each player starts with. Low on this small map, so that the
  /// last round is reached.
  param starting_trains: int 3 to 99 = 5

  /// Train cards dealt to each player in setup.
  param starting_hand: int 0 to 9 = 4

  /// Tickets dealt to each player in setup, and drawn by `draw_tickets`.
  param starting_tickets: int 1 to 3 = 3
  param tickets_per_draw: int 1 to 3 = 3

  /// Tickets a player must keep in the opening turn.
  param opening_keep: int 1 to 3 = 2

  /// A market with this many locomotives is replaced, at most
  /// max_market_replacements times in a row.
  param locomotive_limit: int 1 to 9 = 3
  param max_market_replacements: int 0 to 9 = 3

  /// With at least this many players, both tracks of a double track
  /// can be claimed, by different players.
  param double_track_players: int 2 to 6 = 4

  /// A turn that ends with this many trains or fewer starts the last round.
  param last_round_trains: int 0 to 99 = 2

  /// Bonus for the longest trail.
  param trail_bonus_points: int 0 to 99 = 10

  /// The game is stopped and scored after this many turns.
  param max_turns: int 1 to 100_000 = 1_000
}

players {
  count: 2
}

components {
  /// Card faces and track colors in one enum, because they share values.
  /// A locomotive stands in for any color; a gray track takes any color.
  enum color { red, blue, green, locomotive, gray }

  /// Copies of each train card face. There are no gray cards.
  table train_copies(face: color): int 0 to 20 {
    red: 8
    blue: 8
    green: 8
    locomotive: 10
    gray: 0
  }

  /// 1 for a kept ticket, 0 for a returned one: adds up kept tickets.
  table kept(keep: bool): int 0 to 1 {
    false: 0
    true: 1
  }

  /// Points for claiming a track of each length.
  table track_points(length: int 1 to 4): int 1 to 10 {
    1: 1
    2: 3
    3: 5
    4: 8
  }

  /// A train card: ids 0 to 23 colors, 24 to 33 locomotives.
  card train_card(face: color) {
    copies: train_copies(face)
    start: train_deck
  }

  /// A ticket scores its points if its owner connects its two towns.
  card ticket(a: town, b: town, points: int 1 to 30) {
    start: ticket_deck
    faces {
      ashford, bramble, 3
      ashford, corrin, 4
      ashford, dunmore, 9
      bramble, corrin, 2
      bramble, dunmore, 7
      corrin, dunmore, 5
    }
  }

  /// Points of each player.
  counter score per player: int -1_000 to 1_000 = 0

  /// Trains a player can still place.
  counter trains_left per player: int 0 to 99 = starting_trains

  /// Seat of the player who claimed a track, or 0 while it is free.
  counter claimed_by per track: int 0 to count(players) = 0

  /// Train cards drawn in the current turn. A draw that ends the drawing
  /// (a face-up locomotive, or no card left) sets it to cards_per_draw.
  counter drawn: int 0 to cards_per_draw = 0

  /// The turn after which the game ends, or 0 before the last round.
  counter end_turn: int 0 to max_turns + count(players) = 0

  /// Consecutive passes.
  counter passes: int 0 to count(players) = 0

  /// Tickets completed, set by the final scoring.
  counter tickets_completed per player: int 0 to 6 = 0

  /// Length of the longest trail, set by the final scoring.
  counter trail_length per player: int 0 to 99 = 0

  /// 1 for the players with the longest trail.
  counter trail_bonus per player: int 0 to 1 = 0
}

board {
  /// The rail network.
  graph network {
    /// Towns on the map.
    node town { ashford, bramble, corrin, dunmore }

    /// Tracks with their length and color. Two tracks that join the
    /// same towns form a double track.
    edge track(length: int 1 to 4, color: color) {
      ashford_bramble: ashford, bramble, 2, red
      bramble_corrin: bramble, corrin, 1, blue
      bramble_corrin_2: bramble, corrin, 1, green
      corrin_dunmore: corrin, dunmore, 4, gray
    }
  }
}

zones {
  /// Face-down train cards.
  zone train_deck {
    visibility: hidden
    ordered: true
  }

  /// Face-up train cards anyone may take.
  zone market { visibility: public }

  /// Spent train cards, face up.
  zone discard { visibility: public }

  /// Train cards in hand.
  zone hand per player { visibility: owner }

  /// Face-down tickets.
  zone ticket_deck {
    visibility: hidden
    ordered: true
  }

  /// Tickets drawn but not yet kept or returned.
  zone pending per player { visibility: owner }

  /// Tickets a player keeps until the end.
  zone tickets per player { visibility: owner }
}

setup {
  shuffle train_deck
  shuffle ticket_deck
  deal starting_hand from train_deck to hand
  do refill_market
  deal starting_tickets from ticket_deck to pending
}

turn {
  order: seats

  /// Draw cards, claim a track or draw tickets. Pass only when
  /// nothing else is possible.
  step main {
    when: turns >= count(players)
    choose: draw_face_up, draw_from_deck, claim_route, draw_tickets
    otherwise: pass
  }

  /// Keep some of the tickets just drawn; in the opening turn, the
  /// tickets dealt in setup.
  step choose_tickets {
    when: count(pending(actor)) > 0
    choose: keep_tickets
  }

  /// Draw again while the turn allows more cards.
  step second_draw {
    when: drawn in 1 to cards_per_draw - 1
    repeat: true
    choose: draw_face_up, draw_from_deck
  }
}

actions {
  /// Take a face-up card. A locomotive may only be the first card of
  /// a turn, and then it is the only one.
  action draw_face_up(face: color) {
    require {
      count(market, train_card(face)) > 0
      face != locomotive or drawn == 0
    }
    effect {
      move 1 train_card(face) from market to hand(actor)
      if face == locomotive {
        drawn = cards_per_draw
      } else {
        drawn += 1
      }
      do refill_market
      do stop_drawing_if_stuck
      passes = 0
    }
  }

  /// Take the top card of the deck.
  action draw_from_deck {
    require { count(train_deck) > 0 or count(discard) > 0 }
    effect {
      do draw_card(actor)
      drawn += 1
      do stop_drawing_if_stuck
      passes = 0
    }
  }

  /// Claim a free track: pay its length in cards of one color, with
  /// locomotives standing in for any of them.
  action claim_route(route: track, face: color, locomotives: int 0 to 4) {
    require {
      claimed_by(route) == 0
      // With few players, a claimed track closes its twin for everyone.
      count(players) >= double_track_players or all(claimed_by(t) == 0 for t in parallel(route))
      // Nobody claims both tracks of a double track.
      all(claimed_by(t) != seat(actor) for t in parallel(route))
      locomotives <= route.length
      // Paying with locomotives only: they cover the whole length.
      face != locomotive or locomotives == route.length
      // Paying with a color: at least one card of it, matching the track
      // unless the track is gray.
      face == locomotive or locomotives < route.length
      face == locomotive or route.color == gray or route.color == face
    }
    cost {
      move (route.length - locomotives) train_card(face) from hand(actor) to discard
      move locomotives train_card(locomotive) from hand(actor) to discard
      trains_left(actor) -= route.length
    }
    effect {
      claimed_by(route) = seat(actor)
      score(actor) += track_points(route.length)
      do refill_market
      passes = 0
    }
  }

  /// Draw up to three tickets.
  action draw_tickets {
    require { count(ticket_deck) > 0 }
    effect {
      move min(tickets_per_draw, count(ticket_deck)) from ticket_deck to pending(actor)
      passes = 0
    }
  }

  /// Keep at least one of the pending tickets, opening_keep in the
  /// opening turn. The others go under the ticket deck, lowest first.
  action keep_tickets(keep_1: bool, keep_2: bool, keep_3: bool) {
    require {
      // Only a position that holds a ticket can be kept.
      not keep_2 or count(pending(actor)) >= 2
      not keep_3 or count(pending(actor)) >= 3
      kept(keep_1) + kept(keep_2) + kept(keep_3) >= 1
      turns >= count(players) or kept(keep_1) + kept(keep_2) + kept(keep_3) >= opening_keep
    }
    effect {
      // Highest position first, so that lower positions do not shift.
      if keep_3 {
        move at(pending(actor), 3) to tickets(actor)
      }
      if keep_2 {
        move at(pending(actor), 2) to tickets(actor)
      }
      if keep_1 {
        move at(pending(actor), 1) to tickets(actor)
      }
      move all from pending(actor) to bottom of ticket_deck
      passes = 0
    }
  }

  /// Do nothing. Offered only when no other action is possible.
  action pass {
    effect {
      passes += 1
    }
  }
}

procedures {
  /// If the deck is empty, the discards become a new shuffled deck.
  procedure restock_deck {
    if count(train_deck) == 0 and count(discard) > 0 {
      move all from discard to bottom of train_deck
      shuffle train_deck
    }
  }

  /// Draw the top train card into a hand, restocking the deck first.
  procedure draw_card(p: player) {
    do restock_deck
    if count(train_deck) > 0 {
      move 1 from train_deck to hand(p)
    }
  }

  /// Turn up cards until the market is full or no card is left.
  procedure fill_market {
    for slot in 1 to market_size {
      if count(market) < market_size {
        do restock_deck
        if count(train_deck) > 0 {
          move 1 from train_deck to market
        }
      }
    }
  }

  /// Fill the market, then replace it while it shows locomotive_limit
  /// locomotives, at most max_market_replacements times.
  procedure refill_market {
    do fill_market
    for replacement in 1 to max_market_replacements {
      if count(market, train_card(locomotive)) >= locomotive_limit {
        move all from market to discard
        do fill_market
      }
    }
  }

  /// End the drawing when no card can be drawn any more.
  procedure stop_drawing_if_stuck {
    if count(train_deck) == 0 and count(discard) == 0 {
      if count(market, train_card(locomotive)) == count(market) {
        drawn = cards_per_draw
      }
    }
  }
}

triggers {
  /// A player who ends a turn with last_round_trains trains or fewer
  /// starts the last round: everyone, that player included, has one
  /// more turn.
  trigger last_round {
    on: turn_end
    when: end_turn == 0 and trains_left(actor) <= last_round_trains
    effect {
      end_turn = turns + count(players)
    }
  }

  /// Every turn starts with no card drawn.
  trigger new_turn {
    on: turn_end
    effect {
      drawn = 0
    }
  }
}

end {
  /// The last round is over.
  condition final_round {
    when: end_turn > 0 and turns >= end_turn
    outcome: by_score
  }

  /// Every player passed, one after another.
  condition stalemate {
    when: passes >= count(players)
    outcome: by_score
  }

  /// Long games are stopped and scored.
  condition turn_limit {
    when: turns >= max_turns
    outcome: by_score
  }
}

scoring {
  final {
    for p in players {
      for t in tickets(p) {
        if connected(t.a, t.b, r for r in track if claimed_by(r) == seat(p)) {
          score(p) += t.points
          tickets_completed(p) += 1
        } else {
          score(p) -= t.points
        }
      }
      trail_length(p) = longest_trail(r.length for r in track if claimed_by(r) == seat(p))
    }
    for p in players {
      if trail_length(p) > 0 and all(trail_length(p) >= trail_length(q) for q in players) {
        score(p) += trail_bonus_points
        trail_bonus(p) = 1
      }
    }
  }
  rank_by: score, tickets_completed, trail_bonus
}
```

Notes that a reader of the sketch may want:

- `color` holds the card faces and the track colors, because they share values (section 6.1). `gray` cards have 0 copies, so `train_card` has ids 0 to 23 for the colors and 24 to 33 for the locomotives, and `ticket` has ids 34 to 39 in row order.
- `claim_route` has one candidate per way to pay: `face` is the color of the cards, `locomotives` how many locomotives replace cards. Paying only with locomotives is `face: locomotive` with `locomotives` equal to the length. The cost moves cards with patterns of one face (sections 8.6, 9.1); if the hand lacks them the cost cannot be paid and the candidate is not legal (section 10.3).
- `keep_tickets` counts the kept tickets with the table `kept`, reads the pending tickets by position (section 8.6) and moves the highest position first (section 9.8); the tickets it does not keep go under the deck in ascending id order, lowest first.
- With the default params a player who claims the long track has at most one train left, so the last round (`final_round`) is reached in ordinary play; `stalemate` ends games in which nobody can claim any more.
- `pass` is the `otherwise` action of `main`: it is legal exactly when no other action of the step is.
- The game ends at the end of a turn, after the `turn_end` triggers: `last_round` sets `end_turn`, and `final_round` is checked after it (sections 10.4, 10.10).

### 17.3 Conformance of the sketch

| Construct in the sketch | Rule |
|---|---|
| `procedures` between `actions` and `triggers` | 5.1 |
| `table train_copies`, `table kept`, `table track_points`: every key once, in canonical order | 7.4 |
| `copies: train_copies(face)`: a card field in `copies` | 6.5, 7.4 |
| `card ticket(...)` with `faces`: ids in row order | 7.4 |
| `edge track(length: ..., color: ...)` rows; `route.length`, `route.color`; `parallel(route)` | 7.5, 8.5 |
| `when:`, `repeat: true`, `otherwise: pass` in `turn`; `actor` in a guard is the current player | 7.8, 10.10 |
| `move 1 train_card(face) from market to hand(actor)`: unordered source, pattern of one face | 8.6, 9.1 |
| `cost { move ... train_card(face) from hand(actor) to discard }`: payable only with the cards | 9.1, 10.3 |
| `move at(pending(actor), 3) to tickets(actor)`: position, highest first | 8.6, 9.8 |
| `do refill_market`, `do draw_card(actor)`: no recursion, no `actor` inside | 7.15, 9.9 |
| reshuffle inside `restock_deck`, not an `emptied` trigger | 7.10, 16 |
| `on: turn_end` triggers, `turns` already counted | 7.10, 10.10 |
| `for t in tickets(p)`, `t.points`: a zone as a set | 8.5 |
| `connected(...)` and `longest_trail(...)` with a filter | 8.7 |
| every zone has a source; every action is offered (`pass` through `otherwise`) | 14.1, 14.2 |

## 18. Beyond v0

v0 contains what Nim and War need, plus the parts of D-1 that every game needs (boards, triggers, scoring). Everything else enters with the corpus game that needs it, through section 19 (D-11). US-207 added what Ticket to Ride needs (section 18.1); the rest is still left out (section 18.2).

### 18.1 Added for Ticket to Ride (US-207)

The shared rules description of Ticket to Ride (private corpus, US-201 and US-202) lists 22 needs of the game that v0 does not meet, or meets only with a workaround. Each has a construct or a decision:

| # | Need | Construct or decision | Sections |
|---|---|---|---|
| 1 | Turn shape depends on the action taken | Step guards `when:` and `repeat:`; the next step follows from the state, never from a name in an action | 7.8, 10.10 |
| 2 | Opening turn with tickets only | A guard on the main step (`when: turns >= count(players)`) | 7.8 |
| 3 | Pay with cards of one color, take a card by face, count cards of a face | Component patterns in `move` and `count(z, p)` | 8.6, 9.1 |
| 4 | 12 cards per color and 14 locomotives | One card kind whose `copies` reads its field through a table | 6.5, 7.4 |
| 5 | Value `locomotive` and kind `locomotive` collide | Decision: no change; one card kind with a field (need 4) needs no kind of that name, and contextual values free other names (section 3.7) | 3.7, 7.4 |
| 6 | Choosing how to pay, wild cards | Decision: action parameters, as before; patterns (need 3) and costs that must be payable make it exact | 9.1, 10.3 |
| 7 | Keep a subset of drawn tickets by position | `at(z, i)` and `move x to z` | 8.6, 9.8 |
| 8 | Returned tickets go under the deck in id order | Decision: v0 already does it with `move all ... to bottom of`; needs 7 | 9.1 |
| 9 | The same refill rule in five places | Procedures and `do` | 7.15, 9.9 |
| 10 | Reshuffle on demand, possibly twice in one action | A procedure with `if`, not an `emptied` trigger (the trigger has other timing and fires once per unit) | 7.10, 16 |
| 11 | "While, at most k times" loops | Decision: workaround stays, `for i in 1 to k { if ... }`; it is total and exact because nothing changes once the condition is false; a `while` would break D-3 (`E1041` points to `for`) | 9.7, 15.1 |
| 12 | Track length, color and twin | Edge fields in the edge table, one line per track; `parallel(e)` finds the twin | 7.5 |
| 13 | Tickets are 30 cards with given fields, not a product | `faces` rows in a card | 7.4 |
| 14 | Points per track length | Tables | 7.4 |
| 15 | Owner of a track, "no owner" | Decision: counter `claimed_by per track: int 0 to count(players)` with `seat(actor)`, 0 for none; a player-or-nobody type would change the value types, observations and state hashing for one comparison | 7.4 |
| 16 | Predeclared `draw`, `owner` | Outcome, visibility, event and order words became contextual values; `E2006` explains the remaining predeclared names | 3.7, 15.2 |
| 17 | Connectivity in a player's network | `connected`, built in | 8.7 |
| 18 | Longest trail | `longest_trail`, built in, not a Rust function (decision 3 stays for US-706) | 8.7 |
| 19 | `pass` only when nothing else is legal | `otherwise:` in a step | 7.8, 10.3 |
| 20 | Rules at the end of a turn, before end conditions | The `turn_end` event | 7.10, 10.10 |
| 21 | Hidden counters | Decision: not needed; scores stay public and ticket points are added in `final` | 7.4, 12.2 |
| 22 | 45 trains per player | Decision: a counter per player, as in v0 | 7.4 |

Two needs came up while writing the sketch: a zone as the set of a `for` loop (ticket scoring), and filters in comprehensions (the edges of one player). Both are in section 8.5. A conditional expression and named expressions were left out: tables, filters and procedures cover the cases, and each would be a second way to write the same thing.

### 18.2 Still left out

| Left out | Why not now | Expected with |
|---|---|---|
| A "no owner" value and player-valued state | Need 15 of section 18.1 | when a game needs more than a seat number |
| Named expressions, conditional expressions | Tables and filters are enough | when a game needs them |
| Hidden counters, per-player visibility of counters | Need 21 of section 18.1 | when a game needs them |
| Events other than `emptied` and `turn_end`: turn start, after an action | No corpus game needs them | when a game needs them |
| Turn orders other than `seats`, simultaneous actions, actions of other players outside their turn | No corpus game needs them | stage 2 (Pandemic) or later |
| Diagonal and hex grids | No corpus game yet | when a game needs them |
| Fractions in goals, metric vocabulary | US-409 | US-409 |
| Rust function registry for effects outside the DSL | Decision 3. Built-in graph functions were enough for Ticket to Ride; the registry needs its own rules for names, signatures, purity, WASM and the rules hash (R-5) | US-706 |
| Automata for co-operative games | Stage 2 | US-605 |
| Modules, includes, macros | One file is one game (R-5) | not planned |

## 19. Changing this spec

- Any change of the DSL changes this document, adds or updates an example in `games/` and adds a test, in the same branch (process, PRD "Przekazanie do Claude Code").
- A change that a v0 file would read differently needs a new language version (`dsl 1`) and the tool must still say clearly which versions it reads (D-9). Additions that make previously invalid files valid (new sections, statements, functions, codes) stay in version 0 while the project is before its first release.
- Before the first release, a new keyword or predeclared name may also stay in version 0 when no file of the corpus uses it as a name, because no published file can break. The checks of `tests/spec` and of US-208 verify this for Nim and War. After the first release, a new reserved word needs a new version.
- New diagnostic codes are added to section 15 in the same branch that introduces them.

**Why US-207 stays in version 0.** Every construct of US-207 makes previously invalid files valid: new sections, declarations, properties, statements, functions and events. The five new keywords (`table`, `faces`, `procedure`, `procedures`, `do`) and four new predeclared names (`at`, `parallel`, `connected`, `longest_trail`) are not used by Nim or War; the ten words that stopped being predeclared (section 3.7) only make more files valid. Nim and War read the same: their AST gains only empty fields (section 13.4), and their turns, legal actions, states and the vectors of section 11.5 are unchanged. So `dsl 0` stays the only version, and D-9 is unaffected: a tool that does not know the extensions still rejects files it cannot read, with a parse error at the first unknown construct rather than `E1001`, which is acceptable before the first release.

Change log:

| Version | Story | Change |
|---|---|---|
| 0 | US-101 | First version |
| 0 | US-102 | `E1038` and the nesting limit of 20 levels of section 4.4, the same for every construct; the depth contract of section 13.1. Rulings on the first error: `}` where an item's line must end is `E1010`, a second item in a one-line block `E1035`, `@` without a name `E1029` (sections 3.3, 3.5). Section 13: edges are nodes with `doc` and trivia, `end_comments` of `if` live in its branches, comments without a place of their own go to `comments`, `blank_line_before` is fixed to `false` for first items and sections, spans on every object, absent required sections are `null`. The JSON Schema is `crates/rs-dsl/schema/ast.schema.json` |
| 0 | US-207 | Constructs for Ticket to Ride (section 18.1): tables; cards with `faces`; copies per face; edge fields and `parallel`; step `when:`, `repeat:`, `otherwise:`; `procedures` and `do`; the `turn_end` event; component patterns in `move` and `count`; `at` and `move x to z`; zones as sets; comprehension filters; `connected` and `longest_trail`. Outcome, visibility, event and order words became contextual values. Codes `E1039` – `E1041`, `E2040` – `E2047`, `E3014` – `E3017`; `E1034` also covers procedures. AST: section 13.4. The parser code between `E1037` and `E1039` belongs to US-102 (nesting too deep). Fix round: end conditions before a turn that cannot start (`E3016`, section 10.10); filters and the step budget (sections 8.5, 10.8); the sketch moved to `games/rail-sketch/rail_sketch.rsm`; canonical choices (section 3.10); `do name()` is `E1034`; `emptied` without a zone is `E2038` |
| 0 | US-103 | Formatter rulings in section 3.10: expressions are never broken (a line may exceed 100 columns), integer literals from 1_000 up are grouped by three with `_`, comments do not count towards the width, where a trailing comment goes when a list is broken, the order of the lines above an item; empty `cost`, `effect` and `final` blocks are kept and an empty section or `ordered: false` with trivia is kept, so that `parse(format(x)) == parse(x)` holds (previously these blocks were removed). Fix round: `///` after code is `E1031` (section 3.4); a final `\r` is not part of a comment's text (sections 3.1, 13.1); an empty `require` without trivia does not count as the first item for `blank_line_before` (section 13.1) |
| 0 | US-106 | The engine: `apply` checks the legality of its own candidate only, and a seat outside 1 to n is `E3007` (section 10.4, 12.1); text form of a cell `(x, y)` (12.1); chains of triggers of any length without a stack limit (10.5); instance limits `E2048`, `E2049` (10.2, 15.2); the engine's nesting limit for ASTs from other sources (13.1); the order of `neighbors` of a cell is row-major, as section 6.4 says (7.5) |
