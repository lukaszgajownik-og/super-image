//! Parser, AST, validation and formatter for the Rulesmith rules DSL.
//!
//! Core crate: no files, network or threads, builds for
//! `wasm32-unknown-unknown` (N-3), depends on no CLI, report, translator
//! or simulator crate (N-4) and never panics on any input (N-8).
//!
//! The lint attributes below are required in every core crate and checked
//! by `crates/rs-cli/tests/core_lints.rs`. The list of core crates and of the
//! external crates they may use is `[workspace.metadata.rulesmith]` in the
//! root `Cargo.toml`.
//!
//! # Parsing
//!
//! [`parse`] reads the text syntax of `docs/dsl-spec.md` (sections 3 - 5)
//! and returns the canonical AST of section 13, a [`Program`]. Serialised
//! with serde (for example `serde_json::to_string(&program)`), it is the JSON
//! AST that [`AST_SCHEMA`] describes. Errors are [`Diagnostic`]s with a code
//! `E1001` - `E1038` of section 15.1, a span and a help line; the parser
//! stops at the first one.
//!
//! ```
//! let program = rs_dsl::parse("dsl 0\n\nplayers {\n  count: 2\n}\n").unwrap();
//! assert_eq!(program.players.map(|p| p.max), Some(2));
//!
//! let error = rs_dsl::parse("dsl 1\n").unwrap_err();
//! assert_eq!(error.code, rs_dsl::Code::E1001);
//! ```
//!
//! # Formatting
//!
//! [`format`] writes the canonical text of section 3.10 for a [`Program`]:
//! for an AST from [`parse`], `parse(format(p)) == p` (equality without
//! spans, section 13.1) and formatting again changes nothing, so a file in
//! canonical form comes back byte for byte. [`format_source`] parses and
//! formats in one call.
//!
//! ```
//! let messy = "dsl 0\nzones{zone taken{visibility:public}}\n";
//! let text = rs_dsl::format_source(messy).unwrap();
//! assert_eq!(text, "dsl 0\n\nzones {\n  zone taken { visibility: public }\n}\n");
//! assert_eq!(rs_dsl::format_source(&text).unwrap(), text);
//! ```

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

pub mod ast;
mod check;
pub mod consteval;
mod diagnostic;
mod fixes;
mod format;
mod lexer;
mod locate;
mod parser;
mod span;
pub mod suggest;
mod unsupported;
mod validate;

pub use ast::Program;
pub use check::{Counts, MAX_ERRORS, Report, Stage, arrange, check, check_bytes};
pub use diagnostic::{Code, Details, Diagnostic, Severity, Suggestion};
pub use format::{MAX_WIDTH, format, format_source};
pub use parser::MAX_DEPTH;
pub use span::Span;
pub use validate::validate;

/// The language version this crate reads (D-9, section 3.2).
pub const DSL_VERSION: u64 = 0;

/// JSON Schema (draft 2020-12) of the AST that [`parse`] returns, serialised
/// with serde (section 13 of the spec).
pub const AST_SCHEMA: &str = include_str!("../schema/ast.schema.json");

/// Parses the text of a `.rsm` file.
///
/// A byte order mark is ignored and CRLF is read as LF (section 3.1).
/// An unknown language version is `E1001` and a missing header `E1002`;
/// after them nothing else is read (section 3.2).
pub fn parse(source: &str) -> Result<Program, Diagnostic> {
    let text = lexer::normalize(source);
    lexer::check_header(&text)?;
    let tokens = lexer::lex(&text)?;
    parser::parse_tokens(tokens)
}

/// Parses the bytes of a `.rsm` file; invalid UTF-8 is `E1003`.
pub fn parse_bytes(source: &[u8]) -> Result<Program, Diagnostic> {
    parse(lexer::decode(source)?)
}
