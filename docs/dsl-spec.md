# Rulesmith DSL v0 specification

Status: normative, language version `0`. Story: US-101. Requirements: D-1 – D-4, D-8 – D-11, T-4, decision 1 and decision 4 of the PRD.

This document is the only contract between the sessions that build the parser and AST (US-102), the formatter (US-103), the validator (US-104), the engine (US-106 – US-111), the reference implementation (US-202) and the translator (M5). Two independent implementations that follow it must produce the same parse result, the same diagnostics codes, the same legal actions in the same order and the same states for the same seed and action list.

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

Fragments of every v0 construct in canonical form. This is a cheat sheet, not one valid file: in a file, each fragment sits inside its section block (`params { ... }`), and sections come in the order of the first comment.

```text
dsl 0
// Sections, in this order: game params players components board zones setup turn actions
// triggers end scoring invariants goals. A comment runs to the end of the line.
/// A doc comment describes the declaration below it.
@assume A1 "What the translator assumed about the line below, and why."
game nim {
  title: "Nim"
}
param max_take: int 1 to 20 = 3
param open_hands: bool = false
count: 2 to 4
enum suit { clubs, diamonds, hearts, spades }
token stone {
  copies: 3 * max_take
  start: supply
}
card playing_card(rank: int 2 to 14, suit: suit) { start: box }
counter score per player: int 0 to 500 = 0
graph map {
  node city { north, south }
  edge road { north_south: north, south }
}
zone heap per heap_name { visibility: public }
zone pile per player {
  visibility: hidden
  ordered: true
}
shuffle box
deal all from box to pile
order: seats
step main { choose: take, pass }
action take(which: heap_name, amount: int 1 to max_take) {
  require { count(heap(which)) >= amount }
  cost {
    score(actor) -= 1
  }
  effect {
    move amount from heap(which) to taken
  }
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
// a grid in board: grid field { cell square, width: 8, height: 8 }, one item per line.
// Statements: move N|all from Z to [bottom of] Z, deal, shuffle Z, let x = e,
//   let x = roll A to B, c = e, c += e, c -= e, if/else if/else, for x in S.
// Expressions: or, and, not, == != < <= > >=, e in A to B, + - * / mod, true, false.
```

## 3. Files and lexical structure

### 3.1 Files

- One file is one game. There is no include, import, macro or template (D-11, report hash R-5).
- Extension `.rsm`, for example `games/nim/nim.rsm`.
- Encoding UTF-8. A byte order mark at the start is accepted and ignored. Invalid UTF-8 is error `E1003`.
- Line ends are LF. CRLF is accepted and read as LF. The formatter writes LF and a final newline.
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

- One item per line. An item is a declaration, a property, a statement, a condition line in `require`, or a block opener. A newline ends the item. There are no semicolons (`;` is `E1014`).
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
- Naming conventions (not enforced, but the translator and all examples follow them): components and enum values are singular nouns (`stone`, `train_card`, `red`); zones are places at the table (`draw_pile`, `hand`); actions are verbs in the imperative (`take`, `claim_route`); params name the number they hold (`max_take`, `cards_per_draw`); triggers, conditions, invariants and goals are short `snake_case` phrases that read well in a report (`reshuffle`, `last_stone_taken`).

### 3.7 Keywords and predeclared names

**Keywords** are reserved by the grammar and can never be names (`E1018`). There are 59:

```text
dsl game params players components board zones setup turn actions
triggers end scoring invariants goals
param enum token card counter graph node edge grid cell zone step action
trigger condition invariant goal per
require cost effect final
move deal shuffle let roll if else for in from to bottom of all
and or not mod true false int bool
```

**Predeclared names** are ordinary identifiers that the language defines in the game's namespace. Declaring one of them again is `E2006`:

```text
player actor turns seats
public owner hidden
count top next seat min max any sum neighbors adjacent
win lose draw by_score emptied
```

**Property keys** are contextual: they are identifiers that have meaning only before `:` in a block that defines them (`title`, `count`, `copies`, `start`, `visibility`, `ordered`, `order`, `choose`, `on`, `when`, `outcome`, `rank_by`, `width`, `height`). They are not reserved, but the convention is not to use them as names.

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

The formatter (US-103) writes exactly one text for each AST. The rules, so that examples, the translator and hand edits agree:

- Two spaces of indentation per block level. No trailing whitespace. File ends with one newline.
- The header `dsl 0` is the first line, followed by one blank line. Sections are separated by one blank line.
- One space around binary operators, after `:` and `,`, around `{` that opens a block, and inside a one-line block (`{ visibility: public }`). No space inside parentheses.
- A trailing `//` comment is separated from the code by two spaces.
- **One-line blocks.** A block is written on one line when all of these hold: it is not a section block; it is not a statement block (`setup`, `cost`, `effect`, `final`, `if`, `else`, `for`); it has exactly one item; that item is itself written on one line (a nested block or a list broken over lines makes the outer block multi-line too); that item has no doc comment, annotation or comment; and the line fits in 100 columns. Otherwise the block has one item per line. So `zone taken { visibility: public }` and `require { count(heap(which)) >= amount }` are one line, but `effect { ... }` with one statement is always three lines.
- **Lists** (enum values, node names, card fields, action parameters, `choose:`, `rank_by:`) are on one line when it fits in 100 columns. Otherwise each element is on its own line, indented one level, with a trailing comma (inside `{ }` and `( )`), or with the line broken after commas (`choose:`, `rank_by:`).
- A trailing comma in a one-line list is removed.
- Empty sections are removed. Empty `cost` or `effect` blocks are removed.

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

Comments are trivia and never appear as tokens. Quoted terminals that are keywords (section 3.7) are keyword tokens. Quoted property keys (`"title"`, `"count"`, `"copies"`, `"start"`, `"visibility"`, `"ordered"`, `"order"`, `"choose"`, `"on"`, `"when"`, `"outcome"`, `"rank_by"`, `"width"`, `"height"`) are `IDENT` tokens with that spelling, followed by `:`.

Two meta-rules are used throughout:

```ebnf
prefix       ::= ( DOC NL )* ( ANNOTATION NL )*
block(X)     ::= "{" NL+ ( prefix X NL+ )* "}"      (* multi-line *)
               | "{" X "}"                           (* one line, exactly one item, no prefix *)
```

`block(X)` is a block whose items are `X`. A `DOC` in a prefix is allowed only when the item is a declaration (section 3.4). There is no empty one-line block: `{}` and `{ }` are `E1010`, with help `put `}` on its own line, or remove the empty block`. An empty block is written over two lines (`invariants {` and `}`); the grammar allows it, section 5.2 decides whether a block may be empty, and the formatter removes empty sections and empty `cost` and `effect` blocks. Items inside one block may be in any grammatical order; the required order is checked afterwards (`E1028`, section 5.2).

### 4.2 File and sections

```ebnf
file             ::= NL* header ( NL+ prefix section )* NL* EOF
header           ::= "dsl" INT

section          ::= game_section | params_section | players_section
                   | components_section | board_section | zones_section
                   | setup_section | turn_section | actions_section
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
enum_decl          ::= "enum" IDENT name_list
name_list          ::= "{" NL* IDENT ( "," IDENT )* ","? NL* "}"
token_decl         ::= "token" IDENT block(component_item)
card_decl          ::= "card" IDENT "(" field ( "," field )* ","? ")" block(component_item)
component_item     ::= "copies" ":" expr | "start" ":" zone_ref
counter_decl       ::= "counter" IDENT ( "per" IDENT )? ":" "int" arith "to" arith "=" arith
field              ::= IDENT ":" type
type               ::= "int" arith "to" arith | "bool" | IDENT

board_section      ::= "board" block(board_decl)
board_decl         ::= graph_decl | grid_decl
graph_decl         ::= "graph" IDENT block(graph_item)
graph_item         ::= node_decl | edge_decl
node_decl          ::= "node" IDENT name_list
edge_decl          ::= "edge" IDENT block(edge_item)
edge_item          ::= IDENT ":" IDENT "," IDENT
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
step_item          ::= "choose" ":" IDENT ( "," IDENT )*

actions_section    ::= "actions" block(action_decl)
action_decl        ::= "action" IDENT ( "(" field ( "," field )* ","? ")" )? block(action_item)
action_item        ::= "require" block(expr) | "cost" block(statement) | "effect" block(statement)

triggers_section   ::= "triggers" block(trigger_decl)
trigger_decl       ::= "trigger" IDENT ( "per" IDENT )? block(trigger_item)
trigger_item       ::= "on" ":" event | "when" ":" expr | "effect" block(statement)
event              ::= IDENT "(" zone_ref ")"                 (* v0: emptied(Z) *)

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

Declarations, for the purpose of `DOC` (section 3.4): `game_section`, `param_decl`, `enum_decl`, `token_decl`, `card_decl`, `counter_decl`, `graph_decl`, `node_decl`, `edge_decl`, `edge_item`, `grid_decl`, `zone_decl`, `step_decl`, `action_decl`, `trigger_decl`, `condition_decl`, `invariant_decl`, `goal_decl`.

### 4.3 Statements

```ebnf
statement     ::= move_stmt | deal_stmt | shuffle_stmt | let_stmt
                | assign_stmt | if_stmt | for_stmt

move_stmt     ::= "move" amount "from" zone_ref "to" ( "bottom" "of" )? zone_ref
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
call          ::= ( IDENT | "all" ) "(" ( args | comprehension )? ")"
args          ::= expr ( "," expr )* ","?
comprehension ::= expr "for" IDENT "in" set_expr
```

Two restrictions that the grammar alone does not express, both checked by the parser:

- `and` and `or` must not appear at the same parenthesis level (`E1016`, help: add parentheses). `a and b and c` and `a or b or c` are fine. `not` binds tighter than both.
- A comparison cannot be an operand of another comparison: `a < b < c` is `E1017`. (The grammar already makes `cmp_expr` non-associative; the dedicated code gives a better message.)

Nesting is limited to 20 levels (`E1038`), so that no file can make a recursive parser or a recursive reader of the AST run out of stack, and the JSON of every AST the parser accepts stays within the 128 levels that common JSON readers allow (section 13.1). The section block is level 1. Every block inside it adds one level: a declaration body, `require`, `cost`, `effect`, `final`, and the block of `if`, `else if`, `else` and `for`. In an expression, the expression itself is at the level of its item, and each of these adds one level for what it contains: parentheses, a call or comprehension (its arguments), unary `-` and `not`, a comparison or `in`, and every operator of a chain (`and`, `or`, `+`, `-`, `*`, `/`, `mod`, `.`), so `a + b + c` is two levels deeper than `a`. A range `A to B` and the key of a zone or counter reference add none. The limit is the same for every construct: a file with exactly 20 levels parses, a file with 21 is `E1038`, reported where the 21st level starts. Real rules stay far below it: Nim reaches 5 levels, War 6, and the deepest line of a Ticket to Ride rule set about 8.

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

Sections appear in this fixed order. Each appears at most once (`E1023`). An unknown word at top level is `E1024`. A section out of order is `E1022` with help naming where it belongs ("move `params` above `players`"). Empty sections are allowed by the parser when written over two lines (`invariants {` and `}` on its own line; `invariants {}` is `E1010`, section 4.1) and removed by the formatter.

| # | Section | Required | Content |
|---|---|---|---|
| 1 | `game` | yes | Name, `title`, doc comment with a one-paragraph description |
| 2 | `params` | no | Named parameters with type and default (D-8) |
| 3 | `players` | yes | `count` |
| 4 | `components` | no | `enum`, `token`, `card`, `counter` |
| 5 | `board` | no | `graph`, `grid` |
| 6 | `zones` | no | `zone` |
| 7 | `setup` | no | Statements run once at the start |
| 8 | `turn` | yes | `order` and `step`s |
| 9 | `actions` | yes | `action` |
| 10 | `triggers` | no | `trigger` |
| 11 | `end` | yes | `condition` |
| 12 | `scoring` | no | `final` and `rank_by` |
| 13 | `invariants` | no | `invariant` |
| 14 | `goals` | no | `goal` |

A missing required section is `E2001`.

### 5.2 Order inside blocks

Where a block has several kinds of items, they come in this order. Out of order is `E1028` with help naming the right place. Each property appears at most once (`E1025`); a property the block does not define is `E1026`; a required property that is missing is `E1027`.

| Block | Items, in order | Required |
|---|---|---|
| `game` | `title` | `title` |
| `players` | `count` | `count` |
| `token`, `card` | `copies`, `start` | `start` (`copies` defaults to 1) |
| `graph` | `node` declarations, then `edge` declarations | at least one `node` |
| `grid` | `cell`, `width`, `height` | all three |
| `zone` | `visibility`, `ordered` | `visibility` (`ordered` defaults to `false`) |
| `turn` | `order`, then `step`s | `order`, at least one `step` |
| `step` | `choose` | `choose` |
| `action` | `require`, `cost`, `effect` | none (each block at most once) |
| `trigger` | `on`, `when`, `effect` | `on`, `effect` |
| `condition` | `when`, `outcome` | both |
| `scoring` | `final`, `rank_by` | `rank_by` |

Declarations inside sections may come in any order, except that their order defines the canonical orders of section 6.4 and section 10.

## 6. Names, scopes and types

### 6.1 One namespace per game

Every name introduced at the top of a section is global and unique in the whole file: the game name, params, enums and their values, component kinds, counters, graphs, node types and node values, edge types and edge values, grids and cell types, zones, steps, actions, triggers, conditions, invariants and goals. A second declaration of the same name, or a declaration of a predeclared name, is `E2006` (help: pick another name, and the line of the first one). So an enum value `red` and a zone `red` cannot both exist.

Card fields (`rank`, `suit`) are attributes, not global names. They live in their component kind and are reached only with `.` (`card.rank`), so `suit: suit` is allowed.

### 6.2 Local names

Local names are introduced by action parameters, `let`, `for` and comprehension variables, and by `per` keys of conditions and triggers (section 7.10, 7.11). A local name is visible from its introduction to the end of the enclosing block (for `for` and comprehensions: inside the body only; for action parameters: in the whole action).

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
| edge type `R` | edges of `R` in declaration order | the edge name | `==`, `!=`, `.a`, `.b` |
| cell type `C` | cells of a grid | `square(x, y)` | `==`, `!=`, `.x`, `.y`, `neighbors`, `adjacent` |
| component | one physical component | `top(z)` | `.attribute` only |

There are no implicit conversions: `bool` is not `int`, enum values of different enums never compare, an `int` is never a player.

Zones and sets are not values. A zone reference may appear only where a zone is expected (`count`, `top`, `move`, `deal`, `shuffle`, `emptied`, `start`). A set may appear only after `in` in `for` and comprehensions, and in `count(...)`.

**Finite types** are `bool`, `int A to B` (with constant bounds), enums, `player`, node types, edge types and cell types. Only finite types may be:

- the type of an action parameter or card field (card fields may not be `player`),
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
| `neighbors(x)` | the canonical order of its type, filtered |
| parameter combinations | lexicographic: the first parameter varies slowest |
| zone instances | zone declaration order, then key order |
| counter instances | counter declaration order, then key order |
| condition and trigger instances | declaration order, then key order |

### 6.5 Constant expressions

Some positions need a value that is known when a game is created, before setup: `copies`, counter ranges and defaults, ranges in types (`int 1 to max_take`), grid `width` and `height`, and keys in `start` and `emptied`.

A constant expression is built only from integer and boolean literals, enum, node and edge values, params, `count(players)`, the operators of section 8 and `min`/`max`. Anything else in these positions is `E2013`. Constant expressions are evaluated once per game instance, after params and the player count are known (section 10.2).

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

v0 boards are not yet used by a corpus game. US-201 (Ticket to Ride) is expected to extend them, for example with edge attributes; such changes follow section 19.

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
- Adjacency is orthogonal: `square(x, y)` neighbours `square(x, y - 1)`, `square(x + 1, y)`, `square(x, y + 1)`, `square(x - 1, y)` when they exist. `neighbors(c)` lists them in canonical cell order (section 6.4), which is the order just given.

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

- `order: seats` is the only order in v0: seat 1, 2, ..., n, then seat 1 again.
- A turn is the current player taking the steps in declaration order. In each step the current player performs exactly one action from the step's `choose` list. After the last step the turn ends, `turns` grows by one and the next seat becomes the current player, starting again at the first step.
- An action may appear in several steps, but at most once in one `choose` list (`E2024`). Every name in `choose` must be an action (`E2004`).
- When a step offers exactly one legal action, the move is forced (the metric "share of forced moves" counts these).
- If the current player has no legal action in the current step, the state is not terminal and has no legal actions. The engine does not skip the step. This is the deadlock the fuzzer looks for (F-1). A game that allows passing must say so with an explicit action.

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
- **`cost`** holds statements that must be fully payable for the action to be legal. Allowed statements: `move` and assignments to counters (`E2021` for others). The cost runs before the effect. "Payable" is defined in section 10.3: a cost that runs out of components (`E3001`) or pushes a counter out of its range (`E3002`) makes the action illegal instead of failing the game.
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

- v0 has one event: `emptied(Z)`, "a statement moved the last component out of zone instance `Z`". `Z` is a zone name, or a zone name with a constant key or with the trigger's own `per` key (`E2038` otherwise).
- `when:` is an optional guard, evaluated when the event happens.
- `effect` holds any statements.
- `trigger t per K { ... }` is one trigger instance per value of `K`. Inside its body the name `K` stands for the current key value (`emptied(hand(player))` in a `per player` trigger), by the exception for `per` keys of section 6.2; `K` cannot be used as a type or set there (`E2008`).
- `actor` in a trigger is the actor of the action during which the trigger fired. Evaluating `actor` in a trigger that fires during setup is rule error `E3011`, raised where `actor` is evaluated. A trigger that mentions `actor` only in a branch that does not run during setup does not fail.
- When and in which order triggers fire is defined in section 10.5. Each trigger instance fires at most once per unit of execution, which keeps the language total (D-3).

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

- `final` runs once, when a condition with `outcome: by_score` ends the game. It may contain any statement except `move`, `deal`, `shuffle` and `roll` (`E2021`). Triggers do not fire in `final`.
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
| `actor` | the player performing the current action (actions, their triggers, end conditions only; `E2012` elsewhere) |
| `turns` | number of completed turns, `int`, 0 after setup |
| `players` | the set of all players (only where a set is expected) |

### 8.5 Functions

| Call | Arguments | Result | Notes |
|---|---|---|---|
| `z`, `z(k)` | zone name, key | zone instance | only where a zone is expected |
| `c`, `c(k)` | counter name, key | `int` | |
| `square(x, y)` | `int`, `int` | cell | for a cell type named `square`; `E3013` out of bounds |
| `count(z)` | zone instance | `int` | number of components in it |
| `count(s)` | set | `int` | number of elements: `count(players)` is the player count |
| `top(z)` | ordered zone instance | component | the component at position 0; `E3005` if empty; `E2016` for an unordered zone |
| `x.f` | component, field name | field value | `E2010` if the kinds that can be in the zone do not all have field `f` of one type (section 14.2) |
| `e.a`, `e.b` | edge | node | end nodes |
| `c.x`, `c.y` | cell | `int` | coordinates |
| `next(p)` | player | player | next seat: `seat(p) mod n + 1` |
| `seat(p)` | player | `int` | 1 to n |
| `min(a, b)`, `max(a, b)` | `int`, `int` | `int` | |
| `neighbors(x)` | node or cell | set | section 7.5 |
| `adjacent(x, y)` | two nodes or two cells | `bool` | section 7.5 |
| `all(e for x in s)` | `bool` body | `bool` | `true` for an empty set |
| `any(e for x in s)` | `bool` body | `bool` | `false` for an empty set |
| `sum(e for x in s)` | `int` body | `int` | 0 for an empty set; each addition checked |

Sets for `for`, comprehensions and `count(s)`: `players`; the name of an enum, node, edge or cell type; a range `A to B`; `neighbors(x)`. Nothing else is a set (`E2008`): in particular `bool` and `player` are not, and all players are written `players`.

Calling a function with the wrong number or kind of arguments is `E2009`. An unknown function name is `E2002`.

## 9. Statements

Primitive statements are `move`, `deal`, `shuffle`, `let` (with or without `roll`) and assignments. `if` and `for` are compound. Triggers are checked after each primitive statement (section 10.5).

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
- **Ambiguity rule (N-1).** `move N` (not `all`) from an unordered zone that can hold distinguishable components is `E2015`: the engine would silently choose which components move. The same holds for `deal N` and `deal all` (section 9.2), because the deal decides which player gets which component. Components are distinguishable when the zone can hold more than one kind, or one `card` kind (which has fields). Which kinds a zone can hold is defined in section 14.2. Nim's heaps hold only `stone` tokens, so `move amount from heap(which) to taken` is fine. The way out is an ordered zone, or (after v0) a component pattern (section 18).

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
2. Evaluate the constant expressions of section 6.5, in declaration order, and check the instance limits: ranges and defaults, including bounds beyond ±(2^53 − 1) (`E2014`), copies (`E2034`), number of components (`E2033`), size of action domains (`E2028`), grid sizes (`E2032`). Constant expressions use the arithmetic of section 8.2, so they can fail with `E3003` (overflow) or `E3004` (division by zero), for example `copies: total / groups` after an override `groups = 0`. `new_game` then returns that code with the location of the expression; no new code is needed, because the failure is the same arithmetic failure as during play.
3. Assign component ids (section 7.4) and fill the start zones (section 7.6). Set every counter to its default.
4. Seed the rules generator from `seed` (section 11.2). Set current player to seat 1, current step to the first step, turns to 0, outcome to none.
5. Run `setup` (section 7.7) as one unit of execution, with triggers. A rule error here fails `new_game`.

### 10.3 Legal actions

`legal_actions(state, player) -> list of actions | rule error`:

1. If the game is over, or `player` is not the current player, the result is empty.
2. Otherwise, for each action name in the current step's `choose` list, in list order, and for each combination of its parameter values in canonical order (section 6.4), the candidate is legal when:
   1. every `require` condition is `true` (evaluated in order, stopping at the first `false`), and
   2. the `cost` is payable: the cost statements, run on a copy of the state as in `apply` (including triggers they fire), finish without `E3001` or `E3002` raised by a statement of the cost block itself.
3. The result is the list of legal candidates in that order. This order is part of the contract: bots choose by index into it (B-7), and the differential test relies on it.

Any other rule error while checking a candidate (overflow, division by zero, `top` of an empty zone, any error inside a trigger, the step budget) is returned as the result of `legal_actions`. Checking legality never changes the state. Randomness used by a trigger during the cost check affects only the discarded copy.

Example: Nim with default params in its first turn offers, in this order, `take(which: left, amount: 1)`, `take(which: left, amount: 2)`, `take(which: left, amount: 3)`, `take(which: middle, amount: 1)`, ..., `take(which: right, amount: 3)`: nine actions.

### 10.4 Applying an action

`apply(state, action) -> state | rule error`:

1. If the game is over: `E3008`. If the action is malformed (unknown name, missing, extra or ill-typed arguments, see section 12.1): `E3012`. If it is not in `legal_actions(state, action.player)`: `E3007`. An implementation may check legality directly with the rules of section 10.3 instead of building the whole list.
2. Run the `cost` statements, then the `effect` statements, as one unit of execution with triggers (section 10.5). `actor` is `action.player`.
3. Advance the turn: if the current step is the last step, `turns` grows by one, the current player becomes the next seat and the current step becomes the first one; otherwise the current step becomes the next one.
4. Check end conditions in instance order. The first one whose `when` holds ends the game: if its outcome is `by_score`, run `scoring.final` (in the same unit, without triggers), then set the outcome (section 12.3).
5. Return the new state.

If any step fails with a rule error, `apply` returns the error with its context (section 10.9) and the input state is unchanged. No partly applied state is ever visible.

### 10.5 Triggers

A **unit of execution** is: the whole `setup`; one `apply` (cost, effect, end conditions and `final`); one legality check of one candidate; one evaluation of one invariant. Each unit has its own set of fired trigger instances, empty at the start.

After each primitive statement S completes, in any block of a unit except `final` (including statements inside trigger effects), the engine:

1. Collects the trigger instances, in instance order (section 6.4), whose event happened during S: for `emptied(Z)`, the zone instance `Z` held at least one component before S and none after S.
2. For each collected instance in that order: if it has already fired in this unit, skip it; otherwise evaluate its `when` guard (if any) now; if it is `true` (or absent), mark the instance as fired and run its effect immediately, depth-first. Statements inside that effect check triggers in the same way.
3. Then the statement after S runs.

A trigger whose guard is `false` is not marked and may fire later in the same unit. Because each instance fires at most once per unit, a chain of triggers is at most as long as the number of trigger instances.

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
- Shown components are given by face, never by id. An ordered zone lists them from the top. An unordered zone lists them in its storage order, ascending id. By the id rule of section 7.4 this is the canonical face order (kind declaration order, then field values in canonical order, first field slowest), so the list is the same whichever copies the zone holds.
- All counters, params, the player count, the current player, the current step, `turns` and the outcome are shown.
- The rules generator state is never shown.

Two states that differ only in what `player` cannot see give equal observations (US-109).

### 10.8 Totality and the step budget (D-3)

The language is total by construction: loops run over finite sets, there are no user functions and no recursion, and triggers fire at most once per instance per unit. Every unit therefore ends. As a guard against very large finite loops (`for i in 1 to 1_000_000_000`), every unit has a **step budget** of 1_000_000 steps. A step is counted for:

- each primitive statement executed,
- each iteration of a `for` body,
- each element visited by `all`, `any` or `sum`,
- each trigger firing.

A step is counted when it is about to start: before the statement executes, before the loop body or comprehension element runs, before the trigger effect runs. The step that would be number 1_000_001 of the unit is not started; the unit stops at that point with rule error `E3006`, located at the statement, loop, comprehension or trigger that would have taken the step. Both implementations must count the same way, so a budget error happens at the same point in both.

### 10.9 Rule errors (E-8)

A rule error ends the operation, never the process. It carries:

- the code (`E3xxx`, section 15.3) and a message,
- the location in the DSL of the statement or expression that failed,
- the operation (`new_game`, `legal_actions`, `apply`, invariant name) and the action being applied, if any,
- the state before the operation, so the failure can be replayed.

The engine API returns rule errors as values. The details of the error type are US-111's.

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

The canonical text form of an action, used in logs, replays and reports, is the name followed by its arguments in declaration order: `take(which: left, amount: 2)`, `flip`. A log line puts the seat in front: `seat 1: take(which: left, amount: 2)`.

An `int` argument outside the range of its parameter type (for example `amount: 7` when the type is `int 1 to max_take` with `max_take = 3`) is malformed, `E3012`, like an argument of the wrong type: the range is part of the type. A well-formed action whose `require` is false or whose cost cannot be paid in this state is `E3007`.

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
- **Depth.** The nesting limit of section 4.4 bounds the JSON too: the JSON of every AST the parser accepts is at most 90 levels of objects and arrays deep (nested `if`s are the deepest, 4 levels of JSON each). A reader that accepts 128 levels, the default limit of serde_json, reads every such AST; a reader must not need more than that, and a tool that writes an AST by other means than the parser keeps to the same limit.

**Trivia.** Everything the formatter needs to reproduce a canonical file byte for byte is in the AST and part of equality. A *trivia object* has these fields:

| Field | Content |
|---|---|
| `assume` | list of `{"id", "text"}`, the `@assume` lines above the item |
| `comments` | list of `//` comments on the lines directly above the item (after its doc comment and annotations are taken out); each entry is the text after `//`, verbatim |
| `trailing_comment` | text after `//` of a comment at the end of the item's first line, or `null`; for an item that opens a multi-line block, the comment after its `{` |
| `blank_line_before` | `true` if one or more blank lines separate the item from the item before it; always `false` for the first item of a block and for sections (see below) |
| `end_comments` | only for items that open a block: `//` comments after the last item of the block, before `}` |

Where trivia live:

- **Declarations, statements and `require` conditions** are nodes and carry the trivia fields themselves, declarations also `doc` (string or `null`). Declarations whose body is a block (`token`, `card`, `graph`, `edge` types, `grid`, `zone`, `step`, `action`, `trigger`, `condition`) and `for` carry `end_comments`; `enum` and `node` take a name list, not a block, so comments inside it follow the list rule below. Every branch of an `if`, the first one included, and its `else` carry the `end_comments` of their own block in their branch object; the `if` node itself has none, and its `trailing_comment` is the comment after the first `{`. An `edge_item` is a declaration (section 4.2), so each edge is a node `{"node": "edge", ...}` with `doc` and trivia.
- **Properties and sub-blocks** (`title:`, `count:`, `copies:`, `start:`, `visibility:`, `ordered:`, `order:`, `choose:`, `on:`, `when:`, `outcome:`, `rank_by:`, `width:`, `height:`, `cell`, and the blocks `require`, `cost`, `effect`, `final`) are not nodes. Their trivia go into the map `property_trivia` of the node that owns the block, keyed by the property key or the block keyword. An entry has the trivia fields, and `end_comments` only for the blocks `require`, `cost`, `effect` and `final`. The map has an entry only for an item whose trivia are not all empty (empty lists, `null`, `false`), so it is usually `{}`. The owners are `game`, `players`, `token`, `card`, `grid`, `zone`, `turn`, `step`, `action`, `trigger`, `condition` and `scoring`. In Nim, the `@assume A1` above `choose:` is in the step: `{"node": "step", "name": "main", "choose": ["take"], ..., "property_trivia": {"choose": {"assume": [{"id": "A1", "text": "A player may not pass. The rules never mention passing."}], "comments": [], "trailing_comment": null, "blank_line_before": false}}}`.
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
| `card` | `name`, `fields` (list of `{"name", "type"}`), `copies`, `start` |
| `counter` | `name`, `per` (name or `null`), `min`, `max`, `default` (exprs) |
| `graph` | `name`, `nodes` (list of `{"node": "node_type", "name", "values"}`), `edges` (list of `{"node": "edge_type", "name", "edges": [{"node": "edge", "name", "a", "b"}]}`); node types, edge types and edges are declarations with `doc` and trivia, edge types also `end_comments` |
| `grid` | `name`, `cell`, `width`, `height` |
| `zone` | `name`, `per`, `visibility` (name), `ordered` (bool) |
| `step` | `name`, `choose` (list of names) |
| `action` | `name`, `params` (list of `{"name", "type"}`), `require` (list of exprs, each with trivia), `cost` (list of statements or `null`), `effect` (list or `null`) |
| `trigger` | `name`, `per`, `on` (`{"event": "emptied", "zone": <zone ref>}`), `when` (expr or `null`), `effect` |
| `condition` | `name`, `per`, `when`, `outcome` (`{"kind": "win" \| "lose" \| "draw" \| "by_score", "player": <expr> \| null}`) |
| `invariant` | `name`, `expr` |
| `goal` | `name`, `metric` (`{"name", "args": [{"name": <name or null>, "value": <goal value or name or null>}]}`), `op` (`">="`, ..., or `"in"`), `value`, `min`, `max`. Goal values are `{"value": <int>, "unit": null \| "percent" \| "pp"}`. All three fields are always present: with a comparison `value` is set and `min`, `max` are `null`; with `in`, `value` is `null` and `min`, `max` are set |

Types: `{"node": "int_type", "min", "max"}`, `{"node": "bool_type"}`, `{"node": "named_type", "name"}`. Zone refs: `{"zone": <name>, "key": <expr> | null}`. `@assume` entries: `{"id", "text"}`.

The parser is syntactic in names that the grammar reads as `IDENT`: `visibility`, `order`, the event of `on:` and the kind of `outcome:` are any names in the AST, and the validator (US-104) checks them.

Statements:

| `node` | Fields |
|---|---|
| `move` | `amount` (expr or `"all"`), `from` (zone ref), `to` (zone ref), `bottom` (bool) |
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
| `comprehension` | `callee` (`"all"`, `"any"`, `"sum"`), `body`, `var`, `over` |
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
     "from": {"zone": "heap", "key": {"node": "name", "name": "which"}},
     "to": {"zone": "taken", "key": null}, "bottom": false}
  ]
}
```

## 14. Static validation

US-104 implements these checks (D-6). Every check reports a code from section 15, a location, and help with a fix where one exists (D-7). Validation runs on the AST without params; checks that need param values run again at `new_game` (section 10.2).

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
| Hygiene | params, zones, enums and counters that nothing uses. Component kinds are not checked: v0 has no expression that names a kind, so every kind would look unused | `W2102` |

### 14.2 What a zone can hold

Several checks need to know which component kinds can ever be in a zone. It is computed per zone declaration (all instances together) as the smallest sets that satisfy:

- every kind whose `start` is an instance of zone `z` is in `kinds(z)`;
- for every `move ... from A to B` and `deal ... from A to B` anywhere in the file, `kinds(A)` is included in `kinds(B)`.

`x.f` with `x = top(z)` (or a local bound to it) is valid when `kinds(z)` is not empty and every kind in it has field `f`, all of the same type. A zone is *distinguishable* (section 9.1) when `kinds(z)` has more than one kind or contains a `card` kind.

## 15. Diagnostic codes

Codes follow the ranges of the US-004 brief. A code never changes meaning; a removed code is never reused. US-102, US-104 and US-111 may add codes within their ranges and must add them to this table in the same branch. Messages start lowercase, have no final period and put names in backticks. The exit code for every `E1xxx` and `E2xxx` from `check` is 3 (`invalid`).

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
| `E1024` | unknown section | use one of: game, params, players, components, board, zones, setup, turn, actions, triggers, end, scoring, invariants, goals |
| `E1025` | duplicate property | remove one of the two `<key>` lines |
| `E1026` | unknown property for this block | this block takes: <keys of the block>; did you mean `<closest key>`? |
| `E1027` | missing required property (for example `visibility`) | add `visibility: public`, `owner` or `hidden` |
| `E1028` | block item out of order (for example `cost` before `require`) | move `<item>` above `<item>`; the order is <order of section 5.2> |
| `E1029` | malformed `@assume`, or `@assume` not directly above an item | write `@assume A1 "text"` directly above the line it is about |
| `E1030` | unknown annotation | the only annotation is `@assume`; use `//` for notes |
| `E1031` | doc comment not followed by a declaration | use `//`, or move the `///` lines directly above a declaration |
| `E1032` | block comments are not supported | use `//` on each line |
| `E1033` | `roll` inside an expression | write `let x = roll A to B` on its own line and use `x` |
| `E1034` | empty parentheses after an action name | remove `()` |
| `E1035` | more than one item on a line, or code after `dsl 0` | put each item on its own line |
| `E1036` | text in an expression | use an enum value |
| `E1037` | name longer than 64 characters | shorten the name |
| `E1038` | blocks or expressions nested more than 20 levels deep (section 4.4) | simplify the nesting |

### 15.2 Validation (`E2xxx`, `W2xxx`)

| Code | Meaning | Typical help |
|---|---|---|
| `E2001` | missing required section | add the section; `end` needs at least one `condition` |
| `E2002` | unknown name | did you mean `<closest name>`? (declared at line <n>) |
| `E2003` | unknown zone | did you mean `<closest zone>`? (declared at line <n>) |
| `E2004` | unknown action | declare `action <name>` in `actions`, or fix the name in `choose` |
| `E2005` | unknown type | use `int A to B`, `bool`, `player` or a declared enum, node, edge or cell type |
| `E2006` | duplicate name, or a predeclared name declared again | rename one of them: all names of a game share one namespace (section 6.1) |
| `E2007` | local name hides another name | pick another name for the local, for example `<name>_n` |
| `E2008` | type mismatch | <expected type> expected here, found <found type> |
| `E2009` | wrong arguments or key | write `<zone>(<key>)` for a zone with `per`, `<zone>` without |
| `E2010` | unknown or ambiguous field | use a field that every component kind in `<zone>` has: <fields> |
| `E2011` | `owner` visibility without `per player` | add `per player` to the zone, or use `public` or `hidden` |
| `E2012` | `actor` is not available here | loop over `players`, or move the rule into an action, a trigger or an end condition |
| `E2013` | not a constant expression | use only literals, params, `count(players)` and arithmetic here |
| `E2014` | empty range, default outside its range, or a bound beyond ±(2^53 − 1) | make the range `A to B` with A ≤ B and put the default inside it |
| `E2015` | ambiguous move or deal from an unordered zone | make `<zone>` `ordered: true`, or use `all`; the engine must not choose components |
| `E2016` | operation needs an ordered zone | add `ordered: true` to `<zone>` |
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
| `E2029` | invalid player count | write `count: N` or `count: A to B` with 1 ≤ A ≤ B ≤ 64 |
| `E2030` | duplicate assumption id | give the new assumption the next unused number |
| `E2031` | invalid edge | join two different nodes of this graph |
| `E2032` | invalid grid size | use `width` and `height` of at least 1 |
| `E2033` | too many components | use at most 1_048_576 components |
| `E2034` | negative `copies` | make `copies` 0 or more for these params |
| `E2035` | unknown parameter in override | did you mean `<closest param>`? |
| `E2036` | parameter override of the wrong type or out of range | use a value in `<type of the param>` |
| `E2037` | player count not allowed by `players` | use a player count in `<count range>` |
| `E2038` | `emptied` needs a fixed zone instance | name a zone, a zone with a constant key, or a zone keyed by the trigger's `per` key |
| `E2039` | `deal` source is an instance of its target zone | deal from a zone without `per player`, such as a deck |
| `W2101` | unresolved assumption | confirm it by deleting the `@assume` line, or change the rule below it |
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

## 16. Contract for the differential test

The engine runs the DSL file of Ticket to Ride (US-201). The reference implementation (US-202) is written without seeing the engine or that file. The differential test (US-203) drives both with the same seed and the same list of actions in the format of section 12.1, and compares scores, claimed routes and game length. For that to work:

1. Both use the rules stream of section 11, the uniform and shuffle algorithms exactly, and nothing else for randomness.
2. Both start from the same initial order of components. With the DSL, the order follows from component ids (section 7.4) and start zones (section 7.6). The shared rules description used by US-201 and US-202 must therefore fix the component list in id order (kinds, field order and value order, copies) and the setup sequence (which zone is shuffled when, how much is dealt), so that the reference can rebuild it.
3. Both list legal actions in the canonical order of section 10.3. The shared description must fix the action names, parameter names, parameter order and value order, so a bot that picks index i picks the same action in both.
4. Both use the same move semantics: one component at a time, position 0 is the top, unordered zones in ascending id order (sections 7.6, 9.1, 9.2).
5. Both apply the turn and end rules of section 10.4: turn advance before end conditions, conditions in declaration order, first match wins.

The War vectors in section 11.5 are a small version of this test that US-112 can run.

## 17. Examples

The corpus files are full examples in canonical form, and they are the examples the translator sees (T-10):

- [`games/nim/nim.rsm`](../games/nim/nim.rsm): params, an enum used as a zone key, identical tokens, unordered public zones, setup, a step with a single action and an `@assume`, an action with parameters and `require`, a comprehension in an end condition, an invariant and goals.
- [`games/war/war.rsm`](../games/war/war.rsm): cards as combinations of fields, hidden ordered zones, `shuffle` and `deal`, `for`, `let`, `top(...).rank`, `if`/`else if`/`else` with `@assume` inside an effect, a `per player` end condition, a turn limit as a draw, `sum` in an invariant and a goal in percentage points.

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

## 18. Beyond v0

v0 contains what Nim and War need, plus the parts of D-1 that every game needs (boards, triggers, scoring). Everything below is deliberately left out (D-11) and enters with the corpus game that needs it, through section 19.

| Left out | Why not now | Expected with |
|---|---|---|
| Component patterns: `move 2 train_card(red) from hand(actor) to discard`, `count(hand(p), train_card(red))` | Needed to pay with specific cards from an unordered hand; Nim and War do not need it | US-201 |
| Wild cards (locomotives), choosing how to pay | Orchestrator decision 7 | US-201 |
| A "no owner" value and player-valued state (`owner(r) = actor`) | Orchestrator decision 7 | US-201 |
| Data tables (`table route(a: city, b: city, length: ...)`) and edge attributes | Ticket to Ride map data | US-201 |
| Named helper expressions (`route_points(length)`) without recursion | Scoring tables | US-201 |
| Longest path and other graph algorithms | Ticket to Ride bonus | US-201, possibly as a Rust function (decision 3) |
| Hidden counters, per-player visibility of counters | Hidden ticket points | US-201 |
| A face-up market that refills | Ticket to Ride card row | US-201 |
| Events other than `emptied`: turn start or end, after an action | No v0 game needs them | when a game needs them |
| Turn orders other than `seats`, simultaneous actions, actions of other players outside their turn | No v0 game needs them | stage 2 (Pandemic) or later |
| Passing or skipping steps automatically | Explicit `pass` action is enough | when a game needs it |
| Diagonal and hex grids | No corpus game yet | when a game needs them |
| Fractions in goals, metric vocabulary | US-409 | US-409 |
| Rust function registry for effects outside the DSL | Decision 3 | US-706 |
| Automata for co-operative games | Stage 2 | US-605 |
| Modules, includes, macros | One file is one game (R-5) | not planned |

## 19. Changing this spec

- Any change of the DSL changes this document, adds or updates an example in `games/` and adds a test, in the same branch (process, PRD "Przekazanie do Claude Code").
- A change that a v0 file would read differently needs a new language version (`dsl 1`) and the tool must still say clearly which versions it reads (D-9). Additions that make previously invalid files valid (new sections, statements, functions, codes) stay in version 0 while the project is before its first release.
- New diagnostic codes are added to section 15 in the same branch that introduces them.

Change log:

| Version | Story | Change |
|---|---|---|
| 0 | US-101 | First version |
| 0 | US-102 | `E1038` and the nesting limit of 20 levels of section 4.4, the same for every construct; the depth contract of section 13.1. Rulings on the first error: `}` where an item's line must end is `E1010`, a second item in a one-line block `E1035`, `@` without a name `E1029` (sections 3.3, 3.5). Section 13: edges are nodes with `doc` and trivia, `end_comments` of `if` live in its branches, comments without a place of their own go to `comments`, `blank_line_before` is fixed to `false` for first items and sections, spans on every object, absent required sections are `null`. The JSON Schema is `crates/rs-dsl/schema/ast.schema.json` |
