//! US-102 N-8 N-10 (tester): the parser fits in the stack of the Windows
//! main thread, 1 MiB, for every file (section 4.4: "no file can make a
//! recursive parser or a recursive reader of the AST run out of stack").
//!
//! The tests run the parser on a thread with a 1 MiB stack, which behaves
//! the same on Linux, macOS and Windows. A stack overflow aborts the whole
//! test binary, so these tests have a binary of their own: an abort here
//! cannot hide the results of the other US-102 tests.

mod tester_common;

use tester_common::*;

// US-102 N-8 N-10: parsing, serialising, reading back and dropping the
// deepest files fits in 1 MiB of stack, in debug builds too (CI runs `cargo
// test` in debug on Windows, and a debug `rulesmith check` parses on the
// main thread). Exactly MAX_DEPTH levels parse; files deeper than the limit
// stop at E1038 before the stack runs out. (Changed in the fix round of
// US-102: the depths follow `rs_dsl::MAX_DEPTH` instead of 64, and the
// outcome of each file is asserted.)
#[test]
fn us102_deepest_files_fit_in_1mib_stack() {
    let max = rs_dsl::MAX_DEPTH as usize;
    for n in [max - 2, max - 1, max, max + 1, 1000] {
        for (what, src) in deep_expressions(n) {
            on_stack(WINDOWS_MAIN_STACK, move || {
                let r = rs_dsl::parse(&src);
                match &r {
                    Ok(p) => {
                        assert!(n < max, "{what}: {} levels accepted", n + 1);
                        let text = serde_json::to_string(p).unwrap();
                        let back: rs_dsl::Program = serde_json::from_str(&text).unwrap();
                        assert_eq!(&back, p, "{what}");
                    }
                    Err(d) => {
                        assert!(n >= max, "{what}: {} levels rejected: {d:?}", n + 1);
                        assert_eq!(d.code, rs_dsl::Code::E1038, "{what}");
                    }
                }
                drop(r);
            });
        }
    }
}
