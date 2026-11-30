//! US-106 N-8 D-3 (section 10.5): statements and trigger firings run on an
//! explicit stack, not on the Rust call stack, so a chain of triggers as
//! long as the number of trigger instances runs on a 1 MiB thread (the
//! stack of a WASM or Windows thread) in a debug build, even with the
//! deepest block nesting the parser accepts inside each trigger. In its own
//! test binary: a stack overflow aborts the process.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side test: runs the engine on a thread with a small stack"
)]

mod common;

use rs_engine::Action;

/// `cells` triggers, each emptying the zone the next one watches, with the
/// move nested in `nest` extra `if` blocks.
fn chain(cells: u32, nest: usize) -> String {
    let mut inner = "move all from spot(n) to sink".to_owned();
    for _ in 0..nest {
        inner = format!("if fired >= 0 {{\n{inner}\n}}");
    }
    format!(
        "dsl 0\n\ngame chain {{\n  title: \"Chain\"\n}}\n\nplayers {{\n  count: 1\n}}\n\n\
         components {{\n  token stone {{\n    copies: {cells}\n    start: pool\n  }}\n  counter fired: int 0 to 1_000_000 = 0\n}}\n\n\
         board {{\n  grid line {{\n    cell sq\n    width: {cells}\n    height: 1\n  }}\n}}\n\n\
         zones {{\n  zone pool {{ visibility: public }}\n  zone spot per sq {{ visibility: public }}\n  zone sink {{ visibility: public }}\n}}\n\n\
         setup {{\n  for s in sq {{\n    move 1 from pool to spot(s)\n  }}\n}}\n\n\
         turn {{\n  order: seats\n  step main {{ choose: go }}\n}}\n\n\
         actions {{\n  action go {{\n    effect {{\n      move all from spot(sq(1, 1)) to sink\n    }}\n  }}\n}}\n\n\
         triggers {{\n  trigger link per sq {{\n    on: emptied(spot(sq))\n    effect {{\n      fired += 1\n\
         for n in neighbors(sq) {{\nif n.x == sq.x + 1 {{\n{inner}\n}}\n}}\n    }}\n  }}\n}}\n\n\
         end {{\n  condition stop {{\n    when: fired >= 1\n    outcome: draw\n  }}\n}}\n"
    )
}

fn run_on_small_stack(cells: u32, nest: usize) -> i64 {
    let source = chain(cells, nest);
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            let rules = common::rules_from(&source);
            let s = common::start(&rules, 1, 0);
            let s = rs_engine::apply(&s, &Action::new(1, "go")).expect("the chain runs");
            s.counter("fired", None).expect("counter")
        })
        .expect("spawn")
        .join()
        .expect("no panic")
}

// US-106 N-8 (section 10.5): 20_000 nested trigger firings, each inside 16
// levels of blocks (the parser's limit of 20 counts the section, the
// trigger, its effect, the `for` and the `if`), on a 1 MiB stack.
#[test]
fn a_chain_of_20_000_triggers_runs_on_a_1_mib_stack() {
    assert_eq!(run_on_small_stack(20_000, 14), 20_000);
}
