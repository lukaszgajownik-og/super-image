//! Handlers of the implemented commands. Each module has `args` (its clap
//! arguments) and `run` (its handler), registered in
//! [`crate::registry::COMMANDS`].

pub mod check;
