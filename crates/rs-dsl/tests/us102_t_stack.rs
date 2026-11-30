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

// US-102 N-8 N-10: parsing, serialising and dropping the deepest files
// fits in 1 MiB of stack, in debug builds too (CI runs `cargo test` in
// debug on Windows, and a debug `rulesmith check` parses on the main
// thread). Files deeper than the limit must stop at E1038 before the
// stack runs out.
#[test]
fn us102_deepest_files_fit_in_1mib_stack() {
    for n in [62, 63, 64, 1000] {
        for (what, src) in deep_expressions(n) {
            on_stack(WINDOWS_MAIN_STACK, move || {
                let r = rs_dsl::parse(&src);
                if let Ok(p) = &r {
                    let text = serde_json::to_string(p).unwrap();
                    assert!(!text.is_empty(), "{what}");
                }
                drop(r);
            });
        }
    }
}
