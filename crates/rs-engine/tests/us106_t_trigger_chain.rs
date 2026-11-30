//! US-106 E-1 N-8 D-3: a long chain of triggers (spec section 10.5: "a
//! chain of triggers is at most as long as the number of trigger
//! instances") must run or fail with a rule error, never overflow the
//! stack. Kept in its own test binary: a stack overflow aborts the whole
//! process, and would hide the results of other tests.

mod tester_common;

use rs_engine::Action;
use tester_common::*;

fn chain_game(cells: u32) -> String {
    src(
        "",
        "2",
        &format!(
            r#"components {{
  token stone {{
    copies: {cells}
    start: pool
  }}
  counter fired: int 0 to 1_000_000 = 0
}}

board {{
  grid line {{
    cell sq
    width: {cells}
    height: 1
  }}
}}

zones {{
  zone pool {{ visibility: public }}
  zone spot per sq {{ visibility: public }}
  zone sink {{ visibility: public }}
}}

setup {{
  for s in sq {{
    move 1 from pool to spot(s)
  }}
}}

turn {{
  order: seats
  step main {{ choose: go }}
}}

actions {{
  action go {{
    effect {{
      move all from spot(sq(1, 1)) to sink
    }}
  }}
}}

triggers {{
  trigger chain per sq {{
    on: emptied(spot(sq))
    effect {{
      fired += 1
      for n in neighbors(sq) {{
        if n.x == sq.x + 1 {{
          move all from spot(n) to sink
        }}
      }}
    }}
  }}
}}

end {{
  condition stop {{
    when: fired == 1_000_000
    outcome: draw
  }}
}}"#
        ),
    )
}

fn run_chain(cells: u32) -> Result<rs_engine::State, rs_engine::RuleError> {
    let state = start(&chain_game(cells), 2, 0);
    rs_engine::apply(&state, &Action::new(1, "go"))
}

// US-106 E-1: a short chain works: each `emptied` fires the next instance
// depth-first.
#[test]
fn us106_t_short_trigger_chain_runs() {
    let state = run_chain(50).expect("50 nested triggers");
    assert_eq!(counter(&state, "fired"), 50);
    assert_eq!(ids(&state, "sink", None).len(), 50);
}

// US-106 N-8 D-3: 20_000 trigger instances that fire one another, about
// 120_000 steps, far inside the step budget: the engine must finish (or
// return a rule error), not abort the process with a stack overflow.
#[test]
fn us106_t_long_trigger_chain_does_not_overflow_the_stack() {
    match run_chain(20_000) {
        Ok(state) => assert_eq!(counter(&state, "fired"), 20_000),
        Err(e) => assert!(e.code.is_rule_error(), "{e}"),
    }
}
