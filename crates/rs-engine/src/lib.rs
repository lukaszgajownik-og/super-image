//! Game state, actions and the interpreter of rules written in the Rulesmith DSL.
//!
//! Core crate: no files, network or threads, builds for
//! `wasm32-unknown-unknown` (N-3), depends on no CLI, report, translator
//! or simulator crate (N-4) and never panics on any input (N-8).
//!
//! The lint attributes below are required in every core crate and checked
//! by `crates/rs-cli/tests/core_lints.rs`. The list of core crates and of the
//! external crates they may use is `[workspace.metadata.rulesmith]` in the
//! root `Cargo.toml`.

#![forbid(unsafe_code)]
// N-8: production code of a core crate must not panic. Tests may.
// D-4: integer arithmetic is checked, never wrapping (spec section 8.2).
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::unreachable,
        clippy::arithmetic_side_effects
    )
)]
// N-3: no files, network, threads, processes, clocks or host environment.
// The banned std paths are listed in this crate's clippy.toml. `forbid`, so
// a local `allow` cannot switch the ban off.
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        clippy::disallowed_macros
    )
)]
