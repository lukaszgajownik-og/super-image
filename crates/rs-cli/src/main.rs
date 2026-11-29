//! The `rulesmith` command-line tool: entry point for all Rulesmith commands.

use std::ffi::OsString;
use std::process::ExitCode;

use rs_cli::app::{self, Environment};

fn main() -> ExitCode {
    app::install_panic_hook();
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let env = Environment::from_process();
    let status = app::run(
        &args,
        &env,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    status.into()
}
