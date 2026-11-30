//! The `rulesmith` command-line tool.
//!
//! The binary in `main.rs` only reads the process environment and calls
//! [`app::run`]. Everything shared by the commands lives here:
//!
//! - [`registry`]: the commands, their summaries and milestones;
//! - [`exit`]: exit codes and their names;
//! - [`codes`]: diagnostic codes and their ranges;
//! - [`diagnostic`]: the diagnostic type and its text rendering;
//! - [`envelope`]: the `--json` envelope;
//! - [`color`]: `--color`, `NO_COLOR` and the palette;
//! - [`cli`]: argument parsing and usage errors;
//! - [`scan`]: reading the raw arguments around clap;
//! - [`suggest`]: "did you mean" suggestions;
//! - [`app`]: dispatch, output and the panic safety net;
//! - [`commands`]: the handlers of the implemented commands;
//! - [`source`]: the text of a checked file, for quotes.

pub mod app;
pub mod cli;
pub mod codes;
pub mod color;
pub mod commands;
pub mod diagnostic;
pub mod envelope;
pub mod exit;
pub mod registry;
pub mod scan;
pub mod source;
pub mod suggest;

/// Version of the tool, from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
