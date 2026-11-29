//! Game state, actions and the interpreter of rules written in the Rulesmith DSL.
//!
//! Core crate: no files, network or threads, builds for
//! `wasm32-unknown-unknown` (N-3), depends on no CLI, report, translator
//! or simulator crate (N-4) and never panics on any input (N-8).

#![forbid(unsafe_code)]
// N-8: production code of a core crate must not panic. Tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::unreachable
    )
)]
