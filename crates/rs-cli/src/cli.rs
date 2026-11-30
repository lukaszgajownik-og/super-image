//! Command-line parsing: the clap definition built from the registry, the
//! global flags, and the translation of clap errors into `E0001`-`E0008`.
//!
//! clap renders the help; its error format (`tip:`, `For more information,
//! try '--help'`) and its message texts are never shown. Every parse error
//! becomes a [`Diagnostic`] in the format of the CLI brief.

use std::ffi::{OsStr, OsString};

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::codes;
use crate::color::ColorChoice;
use crate::diagnostic::Diagnostic;
use crate::exit::ExitStatus;
use crate::registry::{self, COMMANDS, CommandSpec};
use crate::scan::{self, command_index, normalize, position, stub_global_flags};
use crate::suggest;

pub use crate::scan::prescan;

/// The name of the binary.
pub const BIN: &str = "rulesmith";

/// One-line description at the top of `rulesmith --help`.
pub const ABOUT: &str = "Design and test board game rules with bots.";

/// Name of the built-in `help` command.
pub const HELP_COMMAND: &str = "help";

/// Id of the catch-all argument of a command that is not implemented yet.
const STUB_ARGS: &str = "args";
/// Id of the argument of `rulesmith help [COMMAND]`.
const HELP_TARGET: &str = "command";

// Ids of the global flags; each equals the flag's long name.
pub(crate) const ID_JSON: &str = "json";
pub(crate) const ID_QUIET: &str = "quiet";
pub(crate) const ID_VERBOSE: &str = "verbose";
pub(crate) const ID_COLOR: &str = "color";

/// The global flags of one invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GlobalOptions {
    /// `--json`: one JSON document on stdout, nothing on stderr.
    pub json: bool,
    /// `-q`, `--quiet`: errors only.
    pub quiet: bool,
    /// `-v`, `--verbose`: more detail.
    pub verbose: bool,
    /// `--color <WHEN>`.
    pub color: ColorChoice,
}

/// What the command line asks for.
#[derive(Debug)]
pub enum Request {
    /// Print help.
    Help {
        /// The registered command whose help is shown, `None` for
        /// `rulesmith` itself and for `help`.
        command: Option<&'static CommandSpec>,
        /// Whether the help is the one of a command (`fuzz --help`, also
        /// `help --help`) rather than of `rulesmith`.
        at_command: bool,
        /// The rendered help text, ending with a newline.
        text: String,
    },
    /// Print the version.
    Version,
    /// No command was given.
    MissingCommand {
        /// The help of `rulesmith`, shown on stderr.
        help: String,
    },
    /// Run a command.
    Run {
        /// The command.
        spec: &'static CommandSpec,
        /// Its arguments as clap parsed them.
        matches: ArgMatches,
    },
}

/// A command line that cannot run: the diagnostic and the exit status it
/// ends with, carried together so nobody has to guess the status from the
/// code (2 for a usage error, 70 for a bug found while parsing).
#[derive(Debug)]
pub struct UsageError {
    /// Exit status of the invocation.
    pub status: ExitStatus,
    /// What is wrong.
    pub diagnostic: Diagnostic,
}

impl UsageError {
    /// A usage error, exit code 2.
    pub fn usage(diagnostic: Diagnostic) -> Box<UsageError> {
        Box::new(UsageError {
            status: ExitStatus::Usage,
            diagnostic,
        })
    }

    /// A bug in the command definitions, exit code 70.
    pub fn internal(diagnostic: Diagnostic) -> Box<UsageError> {
        Box::new(UsageError {
            status: ExitStatus::Internal,
            diagnostic,
        })
    }
}

/// A parsed command line.
#[derive(Debug)]
pub struct Invocation {
    /// Global flags.
    pub options: GlobalOptions,
    /// The request, or the usage error that stops it.
    pub request: Result<Request, Box<UsageError>>,
    /// The registered command named on the command line, if any. Used for
    /// the `command` key of the JSON envelope when parsing fails.
    pub command: Option<&'static CommandSpec>,
}

/// The clap definition of `rulesmith`.
pub fn command() -> Command {
    let mut root = Command::new(BIN)
        .bin_name(BIN)
        .version(crate::VERSION)
        .about(ABOUT)
        .after_help(format!(
            "Run `{BIN} <COMMAND> --help` for details on a command."
        ))
        .subcommand_required(true)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .args_override_self(true)
        .arg(
            Arg::new(ID_JSON)
                .long("json")
                .global(true)
                .action(ArgAction::SetTrue)
                .help("Print one JSON document on stdout"),
        )
        .arg(
            Arg::new(ID_QUIET)
                .short('q')
                .long("quiet")
                .global(true)
                .action(ArgAction::SetTrue)
                .conflicts_with(ID_VERBOSE)
                .help("Print errors only"),
        )
        .arg(
            Arg::new(ID_VERBOSE)
                .short('v')
                .long("verbose")
                .global(true)
                .action(ArgAction::SetTrue)
                .help("Print more detail"),
        )
        .arg(
            Arg::new(ID_COLOR)
                .long("color")
                .global(true)
                .value_name("WHEN")
                .value_parser(ColorParser)
                .default_value("auto")
                .hide_possible_values(true)
                .help("Color output: auto, always, never"),
        )
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .global(true)
                .action(ArgAction::HelpShort)
                .help("Print help"),
        )
        .arg(
            Arg::new("version")
                .short('V')
                .long("version")
                .action(ArgAction::Version)
                .help("Print version"),
        );
    for spec in &COMMANDS {
        root = root.subcommand(subcommand(spec));
    }
    root.subcommand(
        Command::new(HELP_COMMAND)
            .about("Print this message or the help of a command")
            .arg(
                Arg::new(HELP_TARGET)
                    .value_name("COMMAND")
                    .value_parser(clap::value_parser!(OsString))
                    .help("Command to show the help of"),
            ),
    )
}

/// `--color` values: like clap's possible-values parser, but a value that
/// is not UTF-8 is an invalid value too, not a separate kind of error.
#[derive(Debug, Clone, Copy)]
struct ColorParser;

impl TypedValueParser for ColorParser {
    type Value = String;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<String, clap::Error> {
        if value.to_str().is_some() {
            return PossibleValuesParser::new(ColorChoice::VALUES).parse_ref(cmd, arg, value);
        }
        let mut err = clap::Error::new(ErrorKind::InvalidValue).with_cmd(cmd);
        err.insert(
            ContextKind::InvalidArg,
            ContextValue::String(arg.map_or_else(|| "--color".to_owned(), ToString::to_string)),
        );
        err.insert(
            ContextKind::InvalidValue,
            ContextValue::String(value.to_string_lossy().into_owned()),
        );
        err.insert(
            ContextKind::ValidValue,
            ContextValue::Strings(
                ColorChoice::VALUES
                    .iter()
                    .map(|v| (*v).to_owned())
                    .collect(),
            ),
        );
        Err(err)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(ColorChoice::VALUES.iter().map(PossibleValue::new)))
    }
}

fn subcommand(spec: &CommandSpec) -> Command {
    let cmd = Command::new(spec.name).about(spec.help_summary());
    if let Some(args) = spec.args.filter(|_| spec.implemented()) {
        return args(cmd);
    }
    // A planned command accepts and ignores any argument, so the user sees
    // "not implemented" rather than an error about an unknown flag.
    cmd.help_template(format!(
        "{summary}\n\nNot implemented yet: planned for milestone {milestone}.\n\n\
         {{usage-heading}} {{usage}}\n\n{{all-args}}",
        summary = spec.summary,
        milestone = spec.milestone,
    ))
    .override_usage(format!("{BIN} {} [OPTIONS] [ARGS]...", spec.name))
    .arg(
        Arg::new(STUB_ARGS)
            .num_args(0..)
            .allow_hyphen_values(true)
            .trailing_var_arg(true)
            .value_parser(clap::value_parser!(OsString))
            .hide(true),
    )
}

/// Parses the arguments after the program name.
pub fn parse(args: &[OsString]) -> Invocation {
    let args = normalize(args);
    let mut options = prescan(&args);
    let mut request = match try_parse(&args) {
        Ok(matches) => {
            let (parsed, request) = request_from(&args, matches);
            if let Some(parsed) = parsed {
                options = parsed;
            }
            request
        }
        Err(err) => request_from_error(&args, &err),
    };
    // clap misses the conflict when one flag comes before the command and
    // the other after it.
    let runs = matches!(
        request,
        Ok(Request::Run { .. } | Request::MissingCommand { .. })
    );
    if runs && options.quiet && options.verbose {
        let diagnostic = conflict(&args, "--quiet".to_owned(), "--verbose".to_owned());
        request = Err(UsageError::usage(diagnostic));
    }
    Invocation {
        options,
        request,
        command: named_command(&args),
    }
}

/// The registered command named on the command line, without parsing it.
pub fn parse_command_name(args: &[OsString]) -> Option<&'static str> {
    named_command(&normalize(args)).map(|c| c.name)
}

/// The registered command at [`command_index`] of normalized arguments.
fn named_command(args: &[OsString]) -> Option<&'static CommandSpec> {
    command_token(args).and_then(registry::find)
}

/// The command name as typed, if it is UTF-8.
fn command_token(args: &[OsString]) -> Option<&str> {
    command_index(args)
        .and_then(|i| args.get(i))
        .and_then(|a| a.to_str())
}

fn try_parse(args: &[OsString]) -> Result<ArgMatches, clap::Error> {
    command().try_get_matches_from(std::iter::once(OsString::from(BIN)).chain(args.iter().cloned()))
}

fn options_from(matches: &ArgMatches) -> GlobalOptions {
    GlobalOptions {
        json: matches.get_flag(ID_JSON),
        quiet: matches.get_flag(ID_QUIET),
        verbose: matches.get_flag(ID_VERBOSE),
        color: matches
            .get_one::<String>(ID_COLOR)
            .and_then(|v| ColorChoice::parse(v))
            .unwrap_or_default(),
    }
}

/// The request of a successful parse, with the global flags clap saw
/// (`None`: keep the raw scan).
fn request_from(
    args: &[OsString],
    matches: ArgMatches,
) -> (Option<GlobalOptions>, Result<Request, Box<UsageError>>) {
    let options = Some(options_from(&matches));
    let Some((name, sub)) = matches.subcommand() else {
        return (
            options,
            Ok(Request::MissingCommand {
                help: help_text(None),
            }),
        );
    };
    if name == HELP_COMMAND {
        let target = sub.get_one::<OsString>(HELP_TARGET);
        return (options, help_request(target.map(OsString::as_os_str)));
    }
    let Some(spec) = registry::find(name) else {
        let diagnostic =
            Diagnostic::internal(format!("registry has no entry for command `{name}`"));
        return (options, Err(UsageError::internal(diagnostic)));
    };
    if !spec.implemented() {
        // The catch-all argument swallowed everything after the first
        // unknown token; give the global flags among it their meaning by
        // parsing them again right after the command name.
        let globals = stub_global_flags(args);
        if !globals.is_empty() {
            let mut again: Vec<OsString> = args
                .iter()
                .take(command_index(args).map_or(0, |i| i + 1))
                .cloned()
                .collect();
            again.extend(globals);
            return match try_parse(&again) {
                Ok(m) => {
                    let matches = m.subcommand().map(|(_, s)| s.clone()).unwrap_or_default();
                    (Some(options_from(&m)), Ok(Request::Run { spec, matches }))
                }
                Err(err) => (None, request_from_error(&again, &err)),
            };
        }
    }
    let matches = sub.clone();
    (options, Ok(Request::Run { spec, matches }))
}

/// `rulesmith help [COMMAND]`.
fn help_request(target: Option<&OsStr>) -> Result<Request, Box<UsageError>> {
    let Some(target) = target else {
        return Ok(Request::Help {
            command: None,
            at_command: false,
            text: help_text(None),
        });
    };
    match target.to_str() {
        Some(name) if name == HELP_COMMAND || registry::find(name).is_some() => Ok(Request::Help {
            command: registry::find(name),
            at_command: true,
            text: help_text(Some(name)),
        }),
        // Same error, with the same suggestion, as `rulesmith <name>`.
        _ => Err(UsageError::usage(unknown_command(
            &target.to_string_lossy(),
        ))),
    }
}

/// The help of `rulesmith` or of one command, as clap renders it.
pub fn help_text(command_name: Option<&str>) -> String {
    let mut args: Vec<OsString> = command_name.map(OsString::from).into_iter().collect();
    args.push(OsString::from("--help"));
    match try_parse(&args) {
        Err(err) if err.kind() == ErrorKind::DisplayHelp => err.render().to_string(),
        _ => command().render_help().to_string(),
    }
}

fn request_from_error(args: &[OsString], err: &clap::Error) -> Result<Request, Box<UsageError>> {
    match err.kind() {
        ErrorKind::DisplayHelp => Ok(Request::Help {
            command: named_command(args),
            at_command: command_index(args).is_some(),
            text: err.render().to_string(),
        }),
        ErrorKind::DisplayVersion => Ok(Request::Version),
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            Ok(Request::MissingCommand {
                help: help_text(None),
            })
        }
        _ => Err(UsageError::usage(usage_error(err, args))),
    }
}

fn context_string(err: &clap::Error, kind: ContextKind) -> Option<String> {
    match err.get(kind) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        Some(ContextValue::Strings(v)) => v.first().cloned(),
        _ => None,
    }
}

fn context_strings(err: &clap::Error, kind: ContextKind) -> Vec<String> {
    match err.get(kind) {
        Some(ContextValue::Strings(v)) => v.clone(),
        Some(ContextValue::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

/// `--color <WHEN>` becomes `--color`.
fn flag_name(display: &str) -> String {
    display
        .split_whitespace()
        .next()
        .unwrap_or(display)
        .to_owned()
}

/// The command (or `help`) whose usage a bad argument belongs to: the
/// command named on the line, if the argument was typed after it. An
/// argument typed before the command belongs to `rulesmith` itself.
fn owner<'a>(args: &'a [OsString], bad: &str) -> Option<&'a str> {
    let at = command_index(args)?;
    let name = command_token(args)?;
    let known = name == HELP_COMMAND || registry::find(name).is_some();
    let typed_at = args.iter().position(|a| {
        let a = a.to_string_lossy();
        a == bad || a.starts_with(&format!("{bad}="))
    });
    (known && typed_at.is_some_and(|i| i > at)).then_some(name)
}

/// `rulesmith --help` or `rulesmith <owner> --help`.
fn help_command(owner: Option<&str>) -> String {
    match owner {
        Some(name) => format!("{BIN} {name} --help"),
        None => format!("{BIN} --help"),
    }
}

fn command_candidates() -> Vec<&'static str> {
    COMMANDS
        .iter()
        .map(|c| c.name)
        .chain(std::iter::once(HELP_COMMAND))
        .collect()
}

/// `E0001` with the closest command as suggestion.
fn unknown_command(name: &str) -> Diagnostic {
    let help = match suggest::closest(name, &command_candidates()) {
        Some(s) => format!("did you mean `{s}`? Run `{BIN} --help` to see all commands"),
        None => format!("run `{BIN} --help` to see all commands"),
    };
    Diagnostic::error(codes::UNKNOWN_COMMAND, format!("unknown command `{name}`")).with_help(help)
}

/// `E0002` with the closest option of the place it was typed as suggestion.
fn unknown_option(flag: &str, owner: Option<&str>) -> Diagnostic {
    let names = scan::option_names(owner.is_some());
    let longs: Vec<&str> = names.iter().map(|n| n.trim_start_matches('-')).collect();
    let typed = flag.split('=').next().unwrap_or(flag);
    let suggestion = typed
        .strip_prefix("--")
        .and_then(|t| suggest::closest(t, &longs));
    let help = match suggestion {
        Some(s) => format!("did you mean `--{s}`?"),
        None => format!("run `{}` to see all options", help_command(owner)),
    };
    Diagnostic::error(codes::UNKNOWN_OPTION, format!("unknown option `{flag}`")).with_help(help)
}

fn value_help(valid: &[String], flag: &str) -> String {
    if valid.is_empty() {
        format!("add a value after `{flag}`")
    } else {
        format!("use one of: {}", valid.join(", "))
    }
}

/// Whether `flag` (e.g. `--json`) is a known flag that takes no value.
fn takes_no_value(flag: &str) -> bool {
    let long = flag.trim_start_matches('-');
    scan::flags()
        .iter()
        .any(|f| f.long == long && !f.takes_value)
}

/// Translates a clap error into a usage diagnostic (exit code 2).
fn usage_error(err: &clap::Error, args: &[OsString]) -> Diagnostic {
    let arg = context_string(err, ContextKind::InvalidArg).map(|a| flag_name(&a));
    let flag = arg.clone().unwrap_or_default();
    let owner = owner(args, &flag);
    match err.kind() {
        ErrorKind::InvalidSubcommand => {
            let name = context_string(err, ContextKind::InvalidSubcommand).unwrap_or_default();
            unknown_command(&name)
        }
        ErrorKind::UnknownArgument if flag.starts_with('-') => unknown_option(&flag, owner),
        ErrorKind::UnknownArgument => Diagnostic::error(
            codes::INVALID_ARGUMENTS,
            format!("unexpected argument `{flag}`"),
        )
        .with_help(if owner == Some("check") {
            // US-104 brief, section 1: one file per `check`.
            format!("check one file at a time, for example `{BIN} check games/nim/nim.rsm`")
        } else {
            format!("run `{}` to see the usage", help_command(owner))
        }),
        ErrorKind::InvalidValue | ErrorKind::NoEquals | ErrorKind::TooFewValues => {
            let value = context_string(err, ContextKind::InvalidValue).unwrap_or_default();
            let valid = context_strings(err, ContextKind::ValidValue);
            if value.is_empty() {
                Diagnostic::error(codes::MISSING_VALUE, format!("missing value for `{flag}`"))
                    .with_help(value_help(&valid, &flag))
            } else {
                Diagnostic::error(
                    codes::INVALID_VALUE,
                    format!("invalid value `{value}` for `{flag}`"),
                )
                .with_help(value_help(&valid, &flag))
            }
        }
        ErrorKind::TooManyValues | ErrorKind::ValueValidation => {
            let value = context_string(err, ContextKind::InvalidValue).unwrap_or_default();
            let help = if takes_no_value(&flag) {
                format!("`{flag}` takes no value; drop `={value}`")
            } else {
                format!("run `{}` to see the usage", help_command(owner))
            };
            Diagnostic::error(
                codes::INVALID_VALUE,
                format!("invalid value `{value}` for `{flag}`"),
            )
            .with_help(help)
        }
        ErrorKind::ArgumentConflict => {
            let second = context_string(err, ContextKind::PriorArg)
                .map(|a| flag_name(&a))
                .unwrap_or_default();
            conflict(args, flag, second)
        }
        // A safety net for parser errors no case above covers: never clap's
        // own wording.
        _ => Diagnostic::error(codes::INVALID_ARGUMENTS, "invalid arguments")
            .with_help(format!("run `{}` to see the usage", help_command(owner))),
    }
}

/// `E0005`, naming the two options in the order the user typed them.
fn conflict(args: &[OsString], mut first: String, mut second: String) -> Diagnostic {
    if position(args, &second) < position(args, &first) {
        std::mem::swap(&mut first, &mut second);
    }
    Diagnostic::error(
        codes::CONFLICTING_OPTIONS,
        format!("options `{first}` and `{second}` cannot be used together"),
    )
    .with_help("drop one of them")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn error_of(args: &[&str]) -> Diagnostic {
        let inv = parse(&os(args));
        match inv.request {
            Err(e) => e.diagnostic,
            Ok(r) => panic!("expected an error for {args:?}, got {r:?}"),
        }
    }

    // US-004: clap's own definition is consistent.
    #[test]
    fn us004_clap_definition_is_valid() {
        command().debug_assert();
    }

    // US-004: `rulesmith help simulate` is the unknown-command error.
    #[test]
    fn us004_help_of_unknown_command() {
        let d = error_of(&["help", "simulate"]);
        assert_eq!(d.code, codes::UNKNOWN_COMMAND);
        assert_eq!(
            d.help.as_deref(),
            Some("did you mean `sim`? Run `rulesmith --help` to see all commands")
        );
    }

    // US-004: E0008 never repeats clap's text.
    #[test]
    fn us004_unexpected_argument() {
        let d = error_of(&["help", "fuzz", "extra"]);
        assert_eq!(d.code, codes::INVALID_ARGUMENTS);
        assert_eq!(d.message, "unexpected argument `extra`");
        assert_eq!(
            d.help.as_deref(),
            Some("run `rulesmith help --help` to see the usage")
        );
    }

    // US-004: a value for a flag without one.
    #[test]
    fn us004_value_for_flag_without_value() {
        let d = error_of(&["--json=1", "fuzz"]);
        assert_eq!(d.code, codes::INVALID_VALUE);
        assert_eq!(d.message, "invalid value `1` for `--json`");
        assert_eq!(
            d.help.as_deref(),
            Some("`--json` takes no value; drop `=1`")
        );
    }

    // US-004: options are suggested case-insensitively, per place.
    #[test]
    fn us004_option_suggestions() {
        let d = error_of(&["--JSON", "fuzz"]);
        assert_eq!(d.help.as_deref(), Some("did you mean `--json`?"));
        let d = error_of(&["--verison"]);
        assert_eq!(d.help.as_deref(), Some("did you mean `--version`?"));
        let d = error_of(&["help", "--verison"]);
        assert_eq!(
            d.help.as_deref(),
            Some("run `rulesmith help --help` to see all options")
        );
    }
}
