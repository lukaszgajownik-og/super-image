//! Running one invocation: parse, dispatch, print, exit code. Panics are
//! caught and reported as `E9001` with exit code 70.

use std::any::Any;
use std::ffi::OsString;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::value::RawValue;

use crate::cli::{self, GlobalOptions, Invocation, Request};
use crate::codes;
use crate::color::Terminal;
use crate::diagnostic::{self, Diagnostic, Severity};
use crate::envelope::Envelope;
use crate::exit::ExitStatus;
use crate::registry::{COMMANDS, CommandSpec};
use crate::scan;

/// Environment variable that makes a command panic on purpose, so tests can
/// check the panic safety net (exit code 70 instead of 101). Not for users:
/// only debug builds (`cargo build`, `cargo test`) read it; a release build
/// ignores it, so a shipped binary has no way to be crashed on purpose.
pub const TEST_PANIC_VAR: &str = "RULESMITH_TEST_PANIC";

/// What the process learns from its surroundings, read once in `main`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Environment {
    /// `NO_COLOR` and `TERM`.
    pub terminal: Terminal,
    /// stdout is a terminal.
    pub stdout_is_terminal: bool,
    /// stderr is a terminal.
    pub stderr_is_terminal: bool,
    /// Panic inside the command, to test the safety net. Set from
    /// [`TEST_PANIC_VAR`] in debug builds only.
    pub test_panic: bool,
}

impl Environment {
    /// Reads the real process environment.
    pub fn from_process() -> Environment {
        use std::io::IsTerminal;
        let var = std::env::var_os;
        Environment {
            terminal: Terminal::from_vars(var("NO_COLOR").as_deref(), var("TERM").as_deref()),
            stdout_is_terminal: std::io::stdout().is_terminal(),
            stderr_is_terminal: std::io::stderr().is_terminal(),
            test_panic: cfg!(debug_assertions)
                && var(TEST_PANIC_VAR).is_some_and(|v| !v.is_empty()),
        }
    }
}

/// The result of one command, before it is printed.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// `command` of the JSON envelope.
    pub command: Option<String>,
    /// Exit status.
    pub status: ExitStatus,
    /// `result` of the JSON envelope, already serialized.
    pub result: Option<Box<RawValue>>,
    /// Text result on stdout. Hidden by `--quiet` unless
    /// `stdout_despite_quiet` is set.
    pub stdout: Option<String>,
    /// Print `stdout` even with `--quiet` (help and version were asked for
    /// explicitly).
    pub stdout_despite_quiet: bool,
    /// Text that stands on stderr in place of the rendered diagnostics in
    /// text mode (the help shown when no command is given). JSON output
    /// still carries the diagnostics.
    pub stderr_instead_of_diagnostics: Option<String>,
    /// Errors, warnings and notes.
    pub diagnostics: Vec<Diagnostic>,
}

impl Outcome {
    /// An outcome with only a status.
    pub fn new(command: Option<&str>, status: ExitStatus) -> Outcome {
        Outcome {
            command: command.map(str::to_owned),
            status,
            result: None,
            stdout: None,
            stdout_despite_quiet: false,
            stderr_instead_of_diagnostics: None,
            diagnostics: Vec::new(),
        }
    }

    /// An outcome that stops on one error diagnostic.
    pub fn error(command: Option<&str>, status: ExitStatus, diagnostic: Diagnostic) -> Outcome {
        let mut outcome = Outcome::new(command, status);
        outcome.diagnostics.push(diagnostic);
        outcome
    }

    /// Sets the JSON result. A value that cannot be serialized becomes an
    /// internal error.
    #[must_use]
    pub fn with_result<T: Serialize>(mut self, result: &T) -> Outcome {
        match serde_json::value::to_raw_value(result) {
            Ok(raw) => self.result = Some(raw),
            Err(err) => {
                self.status = ExitStatus::Internal;
                self.diagnostics.push(Diagnostic::internal(format!(
                    "cannot serialize the result: {err}"
                )));
            }
        }
        self
    }
}

/// Runs `rulesmith` with `args` (without the program name), printing to `out`
/// and `err`. Returns the exit status. Never panics through: a panic is
/// reported as an internal error.
pub fn run(
    args: &[OsString],
    env: &Environment,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitStatus {
    let raw = cli::prescan(args);
    let attempt = panic::catch_unwind(AssertUnwindSafe(|| {
        let (options, outcome) = execute(args, env);
        let written = emit(&options, &outcome, env, out, err);
        (options, outcome.status, written)
    }));
    let (options, status, written) = match attempt {
        Ok(done) => done,
        Err(payload) => {
            let command = cli::parse_command_name(args);
            let outcome = Outcome::error(
                command,
                ExitStatus::Internal,
                panic_diagnostic(payload.as_ref(), raw.verbose),
            );
            let written = emit(&raw, &outcome, env, out, err);
            (raw, outcome.status, written)
        }
    };
    match written {
        // A closed pipe (`rulesmith ... | head`) is the reader's choice, not
        // a failure.
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            let color = options.color.enabled(env.stderr_is_terminal, &env.terminal);
            let _ = err.write_all(output_error(&e).render(color).as_bytes());
            let _ = err.flush();
            status.combine(ExitStatus::Io)
        }
        _ => status,
    }
}

/// `E5001`: the result could not be written to stdout (full disk, closed
/// file). Always on stderr as text, since stdout is the broken stream.
fn output_error(error: &std::io::Error) -> Diagnostic {
    Diagnostic::error(
        codes::OUTPUT_NOT_WRITTEN,
        "cannot write the output to stdout",
    )
    .with_note(error.to_string())
    .with_help("check that the file or pipe behind stdout can be written to")
}

fn execute(args: &[OsString], env: &Environment) -> (GlobalOptions, Outcome) {
    let Invocation {
        options,
        request,
        command,
    } = cli::parse(args);
    let outcome = match request {
        Err(diagnostic) => {
            let status = if diagnostic.code == codes::INTERNAL {
                ExitStatus::Internal
            } else {
                ExitStatus::Usage
            };
            Outcome::error(command.map(|c| c.name), status, *diagnostic)
        }
        Ok(Request::Version) => {
            let mut outcome =
                Outcome::new(Some("version"), ExitStatus::Ok).with_result(&VersionResult {
                    name: cli::BIN,
                    version: crate::VERSION,
                });
            outcome.stdout = Some(format!("{} {}\n", cli::BIN, crate::VERSION));
            outcome.stdout_despite_quiet = true;
            outcome
        }
        Ok(Request::Help {
            command,
            at_command,
            text,
        }) => {
            let listed: Vec<&CommandSpec> = match command {
                Some(spec) => vec![spec],
                None if at_command => Vec::new(),
                None => COMMANDS.iter().collect(),
            };
            let mut outcome = Outcome::new(Some(cli::HELP_COMMAND), ExitStatus::Ok)
                .with_result(&HelpResult::new(&listed, at_command));
            outcome.stdout = Some(text);
            outcome.stdout_despite_quiet = true;
            outcome
        }
        Ok(Request::MissingCommand { help }) => {
            let diagnostic = Diagnostic::error(codes::MISSING_COMMAND, "missing command")
                .with_help(format!("run `{} --help` to see all commands", cli::BIN));
            let mut outcome = Outcome::error(None, ExitStatus::Usage, diagnostic);
            outcome.stderr_instead_of_diagnostics = Some(help);
            outcome
        }
        Ok(Request::Run { spec, matches: _ }) => {
            if env.test_panic {
                panic!("test panic requested through {TEST_PANIC_VAR}");
            }
            dispatch(spec)
        }
    };
    (options, outcome)
}

/// Runs a registered command. Stories that implement a command add its
/// handler here and set `implemented` in the registry.
fn dispatch(spec: &CommandSpec) -> Outcome {
    if !spec.implemented {
        return not_implemented(spec);
    }
    Outcome::error(
        Some(spec.name),
        ExitStatus::Internal,
        Diagnostic::internal(format!(
            "command `{}` is marked implemented but has no handler",
            spec.name
        )),
    )
}

/// `E0003`, exit code 69.
pub fn not_implemented(spec: &CommandSpec) -> Outcome {
    let diagnostic = Diagnostic::error(
        codes::NOT_IMPLEMENTED,
        format!("`{} {}` is not implemented yet", cli::BIN, spec.name),
    )
    .with_note(format!("planned for milestone {}", spec.milestone))
    .with_help(format!("run `{} --help` to see all commands", cli::BIN));
    Outcome::error(Some(spec.name), ExitStatus::NotImplemented, diagnostic)
}

#[derive(Serialize)]
struct VersionResult {
    name: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
struct HelpResult {
    commands: Vec<HelpCommand>,
    /// Options that work where the help was asked for: `--version` only at
    /// the level of `rulesmith`.
    global_options: Vec<String>,
}

#[derive(Serialize)]
struct HelpCommand {
    name: &'static str,
    summary: &'static str,
    implemented: bool,
    milestone: &'static str,
}

impl HelpResult {
    fn new(commands: &[&CommandSpec], at_command: bool) -> HelpResult {
        HelpResult {
            commands: commands
                .iter()
                .map(|c| HelpCommand {
                    name: c.name,
                    summary: c.summary,
                    implemented: c.implemented,
                    milestone: c.milestone,
                })
                .collect(),
            global_options: scan::option_names(at_command),
        }
    }
}

/// Prints an outcome. Returns the error of writing stdout, if any; errors
/// writing stderr are ignored, as there is nowhere left to report them.
fn emit(
    options: &GlobalOptions,
    outcome: &Outcome,
    env: &Environment,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<()> {
    if options.json {
        let envelope = Envelope::new(
            outcome.command.as_deref(),
            outcome.status,
            outcome.result.as_deref(),
            &outcome.diagnostics,
        );
        out.write_all(envelope.to_line().as_bytes())?;
        return out.flush();
    }
    let mut written = Ok(());
    if let Some(text) = &outcome.stdout
        && (!options.quiet || outcome.stdout_despite_quiet)
    {
        written = out.write_all(text.as_bytes());
    }
    written = written.and_then(|()| out.flush());
    if let Some(text) = &outcome.stderr_instead_of_diagnostics {
        let _ = err.write_all(text.as_bytes());
    } else {
        let shown: Vec<Diagnostic> = outcome
            .diagnostics
            .iter()
            .filter(|d| !options.quiet || d.severity == Severity::Error)
            .cloned()
            .collect();
        if !shown.is_empty() {
            let color = options.color.enabled(env.stderr_is_terminal, &env.terminal);
            let _ = err.write_all(diagnostic::render_all(&shown, None, color).as_bytes());
        }
    }
    let _ = err.flush();
    written
}

/// Where and with what backtrace the last panic happened, recorded by the
/// hook of [`install_panic_hook`].
#[derive(Debug, Clone)]
struct PanicDetails {
    location: Option<String>,
    backtrace: String,
}

static LAST_PANIC: Mutex<Option<PanicDetails>> = Mutex::new(None);

/// Replaces the default panic message ("thread 'main' panicked at ...") with
/// silence and keeps its location and backtrace for the `E9001` report.
/// Called once by `main`; tests of [`run`] work without it.
pub fn install_panic_hook() {
    panic::set_hook(Box::new(|info| {
        let details = PanicDetails {
            location: info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())),
            backtrace: std::backtrace::Backtrace::force_capture().to_string(),
        };
        let mut slot = LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(details);
    }));
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic with a non-text payload".to_owned()
    }
}

/// `E9001` for a caught panic. `--verbose` adds the location and backtrace.
fn panic_diagnostic(payload: &(dyn Any + Send), verbose: bool) -> Diagnostic {
    let mut diagnostic = Diagnostic::internal(panic_message(payload));
    if verbose {
        let details = LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner()).take();
        match details {
            Some(details) => {
                if let Some(location) = details.location {
                    diagnostic = diagnostic.with_note(format!("panicked at {location}"));
                }
                diagnostic =
                    diagnostic.with_note(format!("backtrace:\n{}", details.backtrace.trim_end()));
            }
            None => diagnostic = diagnostic.with_note("no backtrace was recorded"),
        }
    }
    diagnostic
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_args(args: &[&str], env: &Environment) -> (ExitStatus, String, String) {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = run(&args, env, &mut out, &mut err);
        (
            status,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    // US-004 N-8: a panic inside a command becomes E9001 and exit code 70.
    #[test]
    fn us004_panic_is_internal_error() {
        let env = Environment {
            test_panic: true,
            ..Environment::default()
        };
        let (status, out, err) = run_args(&["fuzz"], &env);
        assert_eq!(status, ExitStatus::Internal);
        assert_eq!(status.code(), 70);
        assert!(out.is_empty());
        assert!(err.starts_with(&format!(
            "error[E9001]: internal error: test panic requested through {TEST_PANIC_VAR}\n"
        )));
    }

    // US-004 N-8: the same in JSON.
    #[test]
    fn us004_panic_in_json() {
        let env = Environment {
            test_panic: true,
            ..Environment::default()
        };
        let (status, out, err) = run_args(&["--json", "fuzz"], &env);
        assert_eq!(status, ExitStatus::Internal);
        assert!(err.is_empty());
        assert!(out.contains("\"command\":\"fuzz\",\"status\":\"internal\",\"exit_code\":70"));
        assert!(out.contains("\"code\":\"E9001\""));
    }

    // US-004: a command marked implemented without a handler is a bug, not a
    // crash.
    #[test]
    fn us004_implemented_without_handler() {
        let spec = CommandSpec {
            implemented: true,
            ..COMMANDS[0]
        };
        let outcome = dispatch(&spec);
        assert_eq!(outcome.status, ExitStatus::Internal);
        assert_eq!(
            outcome.diagnostics.first().map(|d| d.code),
            Some(codes::INTERNAL)
        );
    }

    // US-004: quiet hides warnings and notes, never errors.
    #[test]
    fn us004_quiet_keeps_errors_only() {
        let mut outcome = not_implemented(&COMMANDS[4]);
        outcome.diagnostics.push(Diagnostic::new(
            Severity::Warning,
            codes::Code::warning(1),
            "a warning",
        ));
        let options = GlobalOptions {
            quiet: true,
            ..GlobalOptions::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let written = emit(
            &options,
            &outcome,
            &Environment::default(),
            &mut out,
            &mut err,
        );
        assert!(written.is_ok());
        let err = String::from_utf8_lossy(&err);
        assert!(err.contains("error[E0003]"));
        assert!(!err.contains("a warning"));
    }
}

#[cfg(test)]
mod io_tests {
    use super::*;

    /// A stdout that is always full.
    struct Full;

    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from_raw_os_error(28))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A stdout whose reader went away.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // US-004 N-8: output that cannot be written is an io error (5, E5001).
    #[test]
    fn us004_full_stdout_is_io_error() {
        for args in [&["--help"][..], &["--json", "--version"]] {
            let args: Vec<OsString> = args.iter().map(OsString::from).collect();
            let mut err = Vec::new();
            let status = run(&args, &Environment::default(), &mut Full, &mut err);
            assert_eq!(status, ExitStatus::Io);
            let err = String::from_utf8_lossy(&err);
            assert!(err.starts_with("error[E5001]: cannot write the output to stdout\n"));
        }
    }

    // US-004: a closed pipe is not an error.
    #[test]
    fn us004_closed_pipe_keeps_status() {
        let args = vec![OsString::from("--help")];
        let mut err = Vec::new();
        let status = run(&args, &Environment::default(), &mut Closed, &mut err);
        assert_eq!(status, ExitStatus::Ok);
        assert!(err.is_empty());
    }
}
