//! US-102 D-5 (tester): where trivia land in the AST (section 13.1). The
//! Python parser of tests/spec/ does not track `//` comments, so the
//! differential test does not cover them; these cases follow the rules of
//! section 13.1 one by one.

mod tester_common;

use serde_json::{Value, json};
use tester_common::*;

const FILE: &str = r#"// h1
// h2
dsl 0  // ht

// above game
/// Doc one.
///Doc two.
///   Doc three.
///
@assume A1 "Game."
game g {
  // above title
  title: "T"  // after title
  // end of game
}  // after game brace

// above params
params {  // params brace

  // above p1
  param p1: bool = true  // p1 trailing

  param p2: bool = false
  //// four slashes
  // end of params
}

components {
  enum e {
    a,  // after a
    // between
    b,
  }
}

actions {
  action act {
    // above require
    require {  // require brace
      // above cond
      true
      @assume A2 "Cond."
      false  // cond trailing
      // end of require
    }
    effect {  // effect brace
      if true {  // if brace
        let x = 1
        // end of if body
      } else if false {  // else-if brace
        let y = 2
        // end of else-if body
      } else {
        let z = 3
        // end of else body
      }  // after if

      let w = 4
      // end of effect
    }
    // end of action
  }
}
// end 1
// end 2
"#;

fn v() -> Value {
    to_json(&parse_ok(FILE))
}

// US-102 D-5: comments above and after the header, and after the last section.
#[test]
fn us102_file_trivia() {
    let v = v();
    assert_eq!(v["header_comments"], json!([" h1", " h2"]));
    assert_eq!(v["header_trailing_comment"], json!(" ht"));
    assert_eq!(v["end_comments"], json!([" end 1", " end 2"]));
}

// US-102 D-5: doc comment text (section 3.4): after `/// ` or after `///`,
// joined with `\n`; an empty `///` line is an empty line of the doc.
#[test]
fn us102_doc_text() {
    let v = v();
    assert_eq!(
        v["game"]["doc"],
        json!("Doc one.\nDoc two.\n  Doc three.\n")
    );
    assert_eq!(v["game"]["assume"][0]["id"], "A1");
    assert_eq!(v["game"]["assume"][0]["text"], "Game.");
}

// US-102 D-5: section trivia go to `section_trivia`, keyed by keyword;
// `doc` and `assume` of `game` stay in the `game` node.
#[test]
fn us102_section_trivia() {
    let v = v();
    let st = &v["section_trivia"];
    assert_eq!(st["game"]["end_comments"], json!([" end of game"]), "{st}");
    assert_eq!(st["params"]["comments"], json!([" above params"]), "{st}");
    assert_eq!(
        st["params"]["trailing_comment"],
        json!(" params brace"),
        "{st}"
    );
    assert_eq!(
        st["params"]["end_comments"],
        json!(["// four slashes", " end of params"]),
        "{st}"
    );
    // Sections never have a blank line before them (section 13.1).
    for (k, e) in st.as_object().unwrap() {
        assert_eq!(e["blank_line_before"], json!(false), "{k}");
    }
    // A section without trivia has no entry.
    assert!(st.get("components").is_none(), "{st}");
    // `}  // after game brace`: a comment after the closing `}` of a
    // multi-line item goes to the `comments` of the item, a section included.
    let game_comments = st["game"]["comments"].as_array().unwrap();
    assert!(
        game_comments.contains(&json!(" above game"))
            && game_comments.contains(&json!(" after game brace")),
        "comment after the closing brace of `game` is lost: {st}"
    );
}

// US-102 D-5: property trivia go to `property_trivia` of the owner, keyed
// by the key; only entries with something in them.
#[test]
fn us102_property_trivia() {
    let v = v();
    let pt = &v["game"]["property_trivia"];
    assert_eq!(pt["title"]["comments"], json!([" above title"]), "{pt}");
    assert_eq!(
        pt["title"]["trailing_comment"],
        json!(" after title"),
        "{pt}"
    );
    assert_eq!(pt["title"]["blank_line_before"], json!(false));
    assert_eq!(pt.as_object().unwrap().len(), 1, "{pt}");
    let act = &v["actions"][0];
    let req = &act["property_trivia"]["require"];
    assert_eq!(req["comments"], json!([" above require"]), "{act}");
    assert_eq!(req["trailing_comment"], json!(" require brace"));
    assert_eq!(req["end_comments"], json!([" end of require"]));
    let eff = &act["property_trivia"]["effect"];
    assert_eq!(eff["trailing_comment"], json!(" effect brace"));
    assert_eq!(eff["end_comments"], json!([" end of effect"]));
    assert_eq!(act["end_comments"], json!([" end of action"]));
}

// US-102 D-5: declarations carry their own trivia; blank lines count only
// between items, never for the first item of a block.
#[test]
fn us102_declaration_trivia() {
    let v = v();
    let p1 = &v["params"][0];
    assert_eq!(p1["comments"], json!([" above p1"]));
    assert_eq!(p1["trailing_comment"], json!(" p1 trailing"));
    assert_eq!(
        p1["blank_line_before"],
        json!(false),
        "first item of the block"
    );
    let p2 = &v["params"][1];
    assert_eq!(p2["blank_line_before"], json!(true));
    assert_eq!(p2["comments"], json!([]));
    assert_eq!(p2["trailing_comment"], json!(null));
}

// US-102 D-5: comments inside a list have no place of their own and go to
// the `comments` of the item that holds the list, in order.
#[test]
fn us102_comments_inside_lists() {
    let v = v();
    let e = &v["components"][0];
    assert_eq!(e["values"], json!(["a", "b"]));
    assert_eq!(e["comments"], json!([" after a", " between"]), "{e}");
}

// US-102 D-5: `require` conditions are nodes with trivia.
#[test]
fn us102_require_trivia() {
    let v = v();
    let req = &v["actions"][0]["require"];
    assert_eq!(req[0]["node"], "bool");
    assert_eq!(req[0]["comments"], json!([" above cond"]));
    assert_eq!(req[1]["assume"][0]["id"], "A2");
    assert_eq!(req[1]["trailing_comment"], json!(" cond trailing"));
}

// US-102 D-5: `if` trivia: the trailing comment of the `if` is the one
// after its first `{`; every branch and the `else` carry their own
// `end_comments`; a comment after the `{` of `else if` or `else`, and
// after the final `}`, goes to the `comments` of the `if`.
#[test]
fn us102_if_trivia() {
    let v = v();
    let eff = &v["actions"][0]["effect"];
    let iff = &eff[0];
    assert_eq!(iff["node"], "if");
    assert_eq!(iff["trailing_comment"], json!(" if brace"));
    assert!(
        iff.get("end_comments").is_none(),
        "the if node has no end_comments of its own: {iff}"
    );
    assert_eq!(
        iff["branches"][0]["end_comments"],
        json!([" end of if body"])
    );
    assert_eq!(
        iff["branches"][1]["end_comments"],
        json!([" end of else-if body"])
    );
    assert_eq!(iff["else"]["end_comments"], json!([" end of else body"]));
    let comments = iff["comments"].as_array().unwrap();
    assert!(comments.contains(&json!(" else-if brace")), "{iff}");
    assert!(comments.contains(&json!(" after if")), "{iff}");
    let w = &eff[1];
    assert_eq!(w["blank_line_before"], json!(true));
}

// US-102 D-5: every comment of the file is somewhere in the AST.
#[test]
fn us102_no_comment_is_lost() {
    let text = serde_json::to_string(&v()).unwrap();
    for line in FILE.lines() {
        if let Some(i) = line.find("//") {
            if line[i..].starts_with("///") && !line[i..].starts_with("////") {
                continue;
            }
            let comment = &line[i + 2..];
            let quoted = serde_json::to_string(comment).unwrap();
            assert!(
                text.contains(&quoted),
                "comment {comment:?} is not in the AST"
            );
        }
    }
}

// US-102 D-5: strings are unescaped (section 3.8); other escapes are E1005;
// a string in an expression is E1036; an unclosed string E1004.
#[test]
fn us102_strings() {
    let game = |t: &str| format!("dsl 0\n\ngame g {{\n  title: \"{t}\"\n}}\n");
    let v = to_json(&parse_ok(&game(r#"a\"b\\c\nd"#)));
    assert_eq!(v["game"]["title"], json!("a\"b\\c\nd"));
    for bad in [r"\t", r"\x41", r"\u{41}", r"\0", r"\'", "\\"] {
        let src = game(bad);
        let d = parse_err(&src);
        assert!(
            matches!(d.code, rs_dsl::Code::E1005 | rs_dsl::Code::E1004),
            "{bad:?}: {d:?}"
        );
    }
    assert_eq!(parse_err(&game(r"\t")).code, rs_dsl::Code::E1005);
    assert_eq!(
        parse_err(&invariant("\"a\" == x")).code,
        rs_dsl::Code::E1036
    );
}

// US-102 D-5: `count: N` gives min == max == N (section 13.2).
#[test]
fn us102_players_count() {
    let v = to_json(&parse_ok("dsl 0\n\nplayers {\n  count: 3\n}\n"));
    assert_eq!(v["players"]["min"], json!(3));
    assert_eq!(v["players"]["max"], json!(3));
}
