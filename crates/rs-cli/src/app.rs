//! Running one invocation: parse, dispatch, print, exit code. Panics are
//! caught and reported as `E9001` with exit code 70.
//!
//! The command runs and its output is rendered inside the panic safety net;
//! the rendered text is written outside it, so a panic never leaves half a
//! JSON document on stdout followed by a second one.

use std::any::Any;
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

use clap::ArgMatches;
use serde::Serialize;
use serde_json::value::RawValue;

use crate::cli::{self, GlobalOptions, Invocation, Request};
use crate::codes;
use crate::color::Terminal;
use crate::diagnostic::{self, Diagnostic, Listing, Severity};
use crate::envelope::Envelope;
use crate::exit::ExitStatus;
use crate::registry::{COMMANDS, CommandSpec};
use crate::scan;
use crate::source::Source;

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

/// What a command handler gets besides its own arguments: the global
/// options, the environment and stdin.
pub struct Context<'a> {
    /// `--json`, `--quiet`, `--verbose`, `--color`.
    pub options: GlobalOptions,
    /// The environment of the process.
    pub env: &'a Environment,
    stdin: RefCell<&'a mut dyn Read>,
}

impl<'a> Context<'a> {
    /// A context reading stdin from `stdin`.
    pub fn new(options: GlobalOptions, env: &'a Environment, stdin: &'a mut dyn Read) -> Self {
        Context {
            options,
            env,
            stdin: RefCell::new(stdin),
        }
    }

    /// Reads all of stdin.
    pub fn read_stdin(&self) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut stdin = self
            .stdin
            .try_borrow_mut()
            .map_err(|_| std::io::Error::other("stdin is already being read"))?;
        stdin.read_to_end(&mut bytes)?;
        Ok(bytes)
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
    /// The text of the file the diagnostics point into, for quotes.
    pub source: Option<Source>,
    /// The file named in the summary line.
    pub file: Option<String>,
    /// Text output shows at most this many diagnostics.
    pub limit: Option<usize>,
    /// Collecting diagnostics stopped after this many errors.
    pub stopped_after: Option<usize>,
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
            source: None,
            file: None,
            limit: None,
            stopped_after: None,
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

/// Runs `rulesmith` with `args` (without the program name), reading stdin
/// from the process and printing to `out` and `err`. Returns the exit
/// status. Never panics through: a panic is reported as an internal error.
pub fn run(
    args: &[OsString],
    env: &Environment,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitStatus {
    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    run_io(args, env, &mut stdin, out, err)
}

/// [`run`] with stdin read from `input`.
pub fn run_io(
    args: &[OsString],
    env: &Environment,
    input: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitStatus {
    let raw = cli::prescan(args);
    let attempt = panic::catch_unwind(AssertUnwindSafe(|| {
        let (options, outcome) = execute(args, env, &mut *input);
        let rendered = render(&options, &outcome, env);
        (options, outcome.status, rendered)
    }));
    let (options, status, rendered) = match attempt {
        Ok(done) => done,
        Err(payload) => {
            let command = cli::parse_command_name(args);
            let outcome = Outcome::error(
                command,
                ExitStatus::Internal,
                panic_diagnostic(payload.as_ref(), raw.verbose),
            );
            let rendered = render_safely(&raw, &outcome, env);
            (raw, outcome.status, rendered)
        }
    };
    let written = write(&rendered, out, err);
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

fn execute(args: &[OsString], env: &Environment, input: &mut dyn Read) -> (GlobalOptions, Outcome) {
    let Invocation {
        options,
        request,
        command,
    } = cli::parse(args);
    let outcome = match request {
        Err(error) => Outcome::error(command.map(|c| c.name), error.status, error.diagnostic),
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
        Ok(Request::Run { spec, matches }) => {
            if env.test_panic {
                panic!("test panic requested through {TEST_PANIC_VAR}");
            }
            let context = Context::new(options, env, input);
            dispatch(spec, &context, &matches)
        }
    };
    (options, outcome)
}

/// Runs a registered command through its handler, or reports that it is
/// planned.
fn dispatch(spec: &CommandSpec, context: &Context<'_>, matches: &ArgMatches) -> Outcome {
    match spec.run {
        Some(handler) => handler(context, matches),
        None => not_implemented(spec),
    }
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
                    implemented: c.implemented(),
                    milestone: c.milestone,
                })
                .collect(),
            global_options: scan::option_names(at_command),
        }
    }
}

/// The text of one invocation, ready to write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Rendered {
    stdout: String,
    stderr: String,
}

/// Renders an outcome as the text of stdout and stderr.
fn render(options: &GlobalOptions, outcome: &Outcome, env: &Environment) -> Rendered {
    if options.json {
        let envelope = Envelope::new(
            outcome.command.as_deref(),
            outcome.status,
            outcome.result.as_deref(),
            &outcome.diagnostics,
        );
        return Rendered {
            stdout: envelope.to_line(),
            stderr: String::new(),
        };
    }
    let mut rendered = Rendered::default();
    if let Some(text) = &outcome.stdout
        && (!options.quiet || outcome.stdout_despite_quiet)
    {
        rendered.stdout.push_str(text);
    }
    if let Some(text) = &outcome.stderr_instead_of_diagnostics {
        rendered.stderr.push_str(text);
    } else {
        let shown: Vec<Diagnostic> = outcome
            .diagnostics
            .iter()
            .filter(|d| !options.quiet || d.severity == Severity::Error)
            .cloned()
            .collect();
        if !shown.is_empty() {
            let color = options.color.enabled(env.stderr_is_terminal, &env.terminal);
            let listing = Listing {
                diagnostics: &shown,
                source: outcome.source.as_ref(),
                file: outcome.file.as_deref(),
                limit: outcome.limit,
                stopped_after: outcome.stopped_after,
            };
            rendered
                .stderr
                .push_str(&diagnostic::render_listing(&listing, color));
        }
    }
    rendered
}

/// Renders the outcome of a caught panic; if even that panics, a fixed
/// `E9001` text.
fn render_safely(options: &GlobalOptions, outcome: &Outcome, env: &Environment) -> Rendered {
    panic::catch_unwind(AssertUnwindSafe(|| render(options, outcome, env))).unwrap_or_else(|_| {
        let text = Diagnostic::internal("panic while reporting a panic").render(false);
        if options.json {
            Rendered {
                stdout: format!(
                    "{{\"schema\":1,\"tool\":\"rulesmith\",\"version\":\"{}\",\"command\":null,\
                     \"status\":\"internal\",\"exit_code\":70,\"result\":null,\"diagnostics\":[]}}\n",
                    crate::VERSION
                ),
                stderr: String::new(),
            }
        } else {
            Rendered {
                stdout: String::new(),
                stderr: text,
            }
        }
    })
}

/// Writes the rendered text: stdout first, flushed, then stderr. Returns
/// the error of writing stdout, if any; errors writing stderr are ignored,
/// as there is nowhere left to report them.
fn write(rendered: &Rendered, out: &mut dyn Write, err: &mut dyn Write) -> std::io::Result<()> {
    let mut written = Ok(());
    if !rendered.stdout.is_empty() {
        written = out.write_all(rendered.stdout.as_bytes());
    }
    written = written.and_then(|()| out.flush());
    if !rendered.stderr.is_empty() {
        let _ = err.write_all(rendered.stderr.as_bytes());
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

    fn handled(context: &Context<'_>, _: &ArgMatches) -> Outcome {
        let mut outcome = Outcome::new(Some("x"), ExitStatus::Ok);
        outcome.stdout = Some(format!("quiet={}\n", context.options.quiet));
        outcome
    }

    // US-104: the registry dispatches to the handler with the context; a
    // command without a handler is planned (exit code 69).
    #[test]
    fn us104_dispatch_through_the_handler() {
        let env = Environment::default();
        let mut stdin: &[u8] = b"";
        let options = GlobalOptions {
            quiet: true,
            ..GlobalOptions::default()
        };
        let context = Context::new(options, &env, &mut stdin);
        let spec = CommandSpec {
            run: Some(handled),
            ..COMMANDS[0]
        };
        let outcome = dispatch(&spec, &context, &ArgMatches::default());
        assert_eq!(outcome.stdout.as_deref(), Some("quiet=true\n"));
        let outcome = dispatch(&COMMANDS[0], &context, &ArgMatches::default());
        assert_eq!(outcome.status, ExitStatus::NotImplemented);
    }

    // US-104: the context reads stdin once.
    #[test]
    fn us104_context_reads_stdin() {
        let env = Environment::default();
        let mut stdin: &[u8] = b"dsl 0\n";
        let context = Context::new(GlobalOptions::default(), &env, &mut stdin);
        assert_eq!(context.read_stdin().ok(), Some(b"dsl 0\n".to_vec()));
        assert_eq!(context.read_stdin().ok(), Some(Vec::new()));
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
        let rendered = render(&options, &outcome, &Environment::default());
        assert!(rendered.stderr.contains("error[E0003]"));
        assert!(!rendered.stderr.contains("a warning"));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert!(write(&rendered, &mut out, &mut err).is_ok());
        assert_eq!(String::from_utf8_lossy(&err), rendered.stderr);
    }

    // US-104: a panic while rendering still gives one JSON document.
    #[test]
    fn us104_render_safely_gives_one_document() {
        let options = GlobalOptions {
            json: true,
            ..GlobalOptions::default()
        };
        let outcome = Outcome::error(None, ExitStatus::Internal, Diagnostic::internal("x"));
        let rendered = render_safely(&options, &outcome, &Environment::default());
        assert_eq!(rendered.stdout.lines().count(), 1);
        assert!(rendered.stderr.is_empty());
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
