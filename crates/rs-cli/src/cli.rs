//! Command-line parsing: the clap definition built from the registry, the
//! global flags, and the translation of clap errors into `E0001`-`E0008`.
//!
//! clap renders the help; its error format (`tip:`, `For more information,
//! try '--help'`) is never shown. Every parse error becomes a
//! [`Diagnostic`].

use std::ffi::{OsStr, OsString};

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::codes;
use crate::color::ColorChoice;
use crate::diagnostic::Diagnostic;
use crate::registry::{self, COMMANDS, CommandSpec};

/// The name of the binary.
pub const BIN: &str = "rulesmith";

/// One-line description at the top of `rulesmith --help`.
pub const ABOUT: &str = "Design and test board game rules with bots.";

/// Name of the built-in `help` command.
pub const HELP_COMMAND: &str = "help";

/// Global flags, in the order `--help --json` lists them.
pub const GLOBAL_OPTIONS: [&str; 6] = [
    "--json",
    "--quiet",
    "--verbose",
    "--color",
    "--help",
    "--version",
];

/// Id of the catch-all argument of a command that is not implemented yet.
const STUB_ARGS: &str = "args";
/// Id of the argument of `rulesmith help [COMMAND]`.
const HELP_TARGET: &str = "command";

const ID_JSON: &str = "json";
const ID_QUIET: &str = "quiet";
const ID_VERBOSE: &str = "verbose";
const ID_COLOR: &str = "color";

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
    /// Print help. `command` is `None` for the help of `rulesmith` itself.
    Help {
        /// The command whose help is shown.
        command: Option<&'static CommandSpec>,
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

/// A parsed command line.
#[derive(Debug)]
pub struct Invocation {
    /// Global flags.
    pub options: GlobalOptions,
    /// The request, or the usage error that stops it.
    pub request: Result<Request, Box<Diagnostic>>,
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
                .value_parser(ColorChoice::VALUES)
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
                    .help("Command to show the help of"),
            ),
    )
}

fn subcommand(spec: &CommandSpec) -> Command {
    let cmd = Command::new(spec.name).about(spec.help_summary());
    if spec.implemented {
        return cmd;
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
        request = Err(Box::new(diagnostic));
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
    command_index(args)
        .and_then(|i| args.get(i))
        .and_then(|a| a.to_str())
        .and_then(registry::find)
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
) -> (Option<GlobalOptions>, Result<Request, Box<Diagnostic>>) {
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
        let target = sub.get_one::<String>(HELP_TARGET).map(String::as_str);
        return (options, help_request(target));
    }
    let Some(spec) = registry::find(name) else {
        let diagnostic =
            Diagnostic::internal(format!("registry has no entry for command `{name}`"));
        return (options, Err(Box::new(diagnostic)));
    };
    if !spec.implemented {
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
fn help_request(target: Option<&str>) -> Result<Request, Box<Diagnostic>> {
    match target {
        None => Ok(Request::Help {
            command: None,
            text: help_text(None),
        }),
        Some(name) if name == HELP_COMMAND || registry::find(name).is_some() => Ok(Request::Help {
            command: registry::find(name),
            text: help_text(Some(name)),
        }),
        // Same error, with the same suggestion, as `rulesmith <name>`.
        Some(name) => match try_parse(&[OsString::from(name)]) {
            Err(err) if err.kind() == ErrorKind::InvalidSubcommand => {
                Err(Box::new(usage_error(&err, &[], None)))
            }
            _ => Err(Box::new(unknown_command(name, None))),
        },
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

fn request_from_error(args: &[OsString], err: &clap::Error) -> Result<Request, Box<Diagnostic>> {
    match err.kind() {
        ErrorKind::DisplayHelp => Ok(Request::Help {
            command: named_command(args),
            text: err.render().to_string(),
        }),
        ErrorKind::DisplayVersion => Ok(Request::Version),
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            Ok(Request::MissingCommand {
                help: help_text(None),
            })
        }
        _ => Err(Box::new(usage_error(err, args, named_command(args)))),
    }
}

/// Moves a command that follows `--` in front of it: `rulesmith -- fuzz x`
/// means `rulesmith fuzz -- x`, because `--` only ends the flags.
fn normalize(args: &[OsString]) -> Vec<OsString> {
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            return match args.get(i + 1) {
                Some(next) if !next.to_string_lossy().starts_with('-') => {
                    let mut out: Vec<OsString> = args.iter().take(i).cloned().collect();
                    out.push(next.clone());
                    out.push(OsString::from("--"));
                    out.extend(args.iter().skip(i + 2).cloned());
                    out
                }
                _ => args.to_vec(),
            };
        }
        if is_color_flag(arg) {
            i += 1;
        } else if !arg.to_string_lossy().starts_with('-') {
            break;
        }
        i += 1;
    }
    args.to_vec()
}

/// Position of the command name: the first token before `--` that is not a
/// flag nor the value of `--color`.
fn command_index(args: &[OsString]) -> Option<usize> {
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            return None;
        }
        if is_color_flag(arg) {
            i += 1;
        } else if !arg.to_string_lossy().starts_with('-') {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_color_flag(arg: &OsStr) -> bool {
    arg == "--color"
}

/// Global flags read from the raw arguments, before and independently of
/// clap. Used when parsing fails, so a usage error still honours `--json`
/// and `--color`.
pub fn prescan(args: &[OsString]) -> GlobalOptions {
    let mut options = GlobalOptions::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let arg = arg.to_string_lossy();
        match arg.as_ref() {
            "--" => break,
            "--json" => options.json = true,
            "--quiet" | "-q" => options.quiet = true,
            "--verbose" | "-v" => options.verbose = true,
            "--color" => {
                if let Some(choice) = iter
                    .next()
                    .and_then(|v| v.to_str())
                    .and_then(ColorChoice::parse)
                {
                    options.color = choice;
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--color=") {
                    if let Some(choice) = ColorChoice::parse(value) {
                        options.color = choice;
                    }
                } else if is_global_short_cluster(other) {
                    options.quiet |= other.contains('q');
                    options.verbose |= other.contains('v');
                }
            }
        }
    }
    options
}

/// `-q`, `-v`, `-h` and clusters of them such as `-qh`.
fn is_global_short_cluster(arg: &str) -> bool {
    arg.strip_prefix('-')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| matches!(c, 'q' | 'v' | 'h')))
}

/// The global flags among the arguments of a planned command, which its
/// catch-all argument would otherwise swallow.
fn stub_global_flags(args: &[OsString]) -> Vec<OsString> {
    let Some(start) = command_index(args) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut iter = args.iter().skip(start + 1);
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        match text.as_ref() {
            "--" => break,
            "--json" | "--quiet" | "--verbose" | "--help" => out.push(arg.clone()),
            "--color" => {
                out.push(arg.clone());
                if let Some(value) = iter.next() {
                    out.push(value.clone());
                }
            }
            other => {
                if other.starts_with("--color=") || is_global_short_cluster(other) {
                    out.push(arg.clone());
                }
            }
        }
    }
    out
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

fn see_all(command: Option<&CommandSpec>) -> String {
    match command {
        Some(spec) => format!("run `{BIN} {} --help` to see all options", spec.name),
        None => format!("run `{BIN} --help` to see all options"),
    }
}

fn unknown_command(name: &str, suggestion: Option<&str>) -> Diagnostic {
    let help = match suggestion {
        Some(s) => format!("did you mean `{s}`? Run `{BIN} --help` to see all commands"),
        None => format!("run `{BIN} --help` to see all commands"),
    };
    Diagnostic::error(codes::UNKNOWN_COMMAND, format!("unknown command `{name}`")).with_help(help)
}

fn value_help(valid: &[String], flag: &str) -> String {
    if valid.is_empty() {
        format!("add a value after `{flag}`")
    } else {
        format!("use one of: {}", valid.join(", "))
    }
}

/// Translates a clap error into a usage diagnostic (exit code 2).
fn usage_error(err: &clap::Error, args: &[OsString], command: Option<&CommandSpec>) -> Diagnostic {
    let arg = context_string(err, ContextKind::InvalidArg).map(|a| flag_name(&a));
    match err.kind() {
        ErrorKind::InvalidSubcommand => {
            let name = context_string(err, ContextKind::InvalidSubcommand).unwrap_or_default();
            let suggestion = context_string(err, ContextKind::SuggestedSubcommand);
            unknown_command(&name, suggestion.as_deref())
        }
        ErrorKind::UnknownArgument if arg.as_deref().is_some_and(|a| a.starts_with('-')) => {
            let flag = arg.unwrap_or_default();
            // An option typed before the command belongs to `rulesmith`.
            let typed_at = args.iter().position(|a| a.as_os_str() == flag.as_str());
            let owner = command.filter(|_| typed_at > command_index(args));
            let help = match context_string(err, ContextKind::SuggestedArg) {
                Some(s) => format!("did you mean `{}`?", flag_name(&s)),
                None => see_all(owner),
            };
            Diagnostic::error(codes::UNKNOWN_OPTION, format!("unknown option `{flag}`"))
                .with_help(help)
        }
        ErrorKind::InvalidValue | ErrorKind::NoEquals | ErrorKind::TooFewValues => {
            let flag = arg.unwrap_or_default();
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
        ErrorKind::ValueValidation => {
            let flag = arg.unwrap_or_default();
            let value = context_string(err, ContextKind::InvalidValue).unwrap_or_default();
            Diagnostic::error(
                codes::INVALID_VALUE,
                format!("invalid value `{value}` for `{flag}`"),
            )
            .with_help(see_all(command))
        }
        ErrorKind::ArgumentConflict => {
            let first = arg.unwrap_or_default();
            let second = context_string(err, ContextKind::PriorArg)
                .map(|a| flag_name(&a))
                .unwrap_or_default();
            conflict(args, first, second)
        }
        _ => Diagnostic::error(codes::INVALID_ARGUMENTS, clap_message(err))
            .with_help(see_all(command)),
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

/// Where `flag` (a long name such as `--quiet`) first appears among `args`,
/// as its long form, its short form or inside a cluster of short flags:
/// (argument index, character index). `None` when it does not appear.
fn position(args: &[OsString], flag: &str) -> Option<(usize, usize)> {
    let long = flag.strip_prefix("--")?;
    let short = command()
        .get_arguments()
        .find(|a| a.get_long() == Some(long))
        .and_then(Arg::get_short);
    args.iter()
        .take_while(|a| *a != "--")
        .enumerate()
        .find_map(|(i, a)| {
            let a = a.to_string_lossy();
            if a == flag || a.starts_with(&format!("{flag}=")) {
                return Some((i, 0));
            }
            let cluster = a.strip_prefix('-').filter(|c| !c.starts_with('-'))?;
            let short = short?;
            cluster.chars().position(|c| c == short).map(|j| (i, j))
        })
}

/// The first line of clap's own message, without its `error: ` prefix and
/// with backticks instead of single quotes.
fn clap_message(err: &clap::Error) -> String {
    let rendered = err.render().to_string();
    let first = rendered.lines().next().unwrap_or_default();
    first
        .strip_prefix("error: ")
        .unwrap_or(first)
        .replace('\'', "`")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    // US-004: clap's own definition is consistent.
    #[test]
    fn us004_clap_definition_is_valid() {
        command().debug_assert();
    }

    // US-004: `--` ends the flags, the command after it is still a command.
    #[test]
    fn us004_double_dash_before_command() {
        assert_eq!(
            normalize(&os(&["--", "fuzz", "x"])),
            os(&["fuzz", "--", "x"])
        );
        assert_eq!(
            normalize(&os(&["--color", "never", "--", "fuzz"])),
            os(&["--color", "never", "fuzz", "--"])
        );
        assert_eq!(
            normalize(&os(&["fuzz", "--", "x"])),
            os(&["fuzz", "--", "x"])
        );
    }

    // US-004: the raw scan finds global flags anywhere before `--`.
    #[test]
    fn us004_prescan() {
        let o = prescan(&os(&["fuzz", "x", "--json", "--color", "always", "-qv"]));
        assert!(o.json && o.quiet && o.verbose);
        assert_eq!(o.color, ColorChoice::Always);
        let o = prescan(&os(&["fuzz", "--", "--json", "--color=never"]));
        assert!(!o.json);
        assert_eq!(o.color, ColorChoice::Auto);
        assert_eq!(prescan(&os(&["--color=never"])).color, ColorChoice::Never);
    }

    // US-004: planned commands keep global flags that follow other arguments.
    #[test]
    fn us004_stub_global_flags() {
        assert_eq!(
            stub_global_flags(&os(&[
                "--json", "fuzz", "a", "--json", "--color", "x", "-x", "-q", "--", "-v"
            ])),
            os(&["--json", "--color", "x", "-q"])
        );
    }

    // US-004: `rulesmith help simulate` is the unknown-command error.
    #[test]
    fn us004_help_of_unknown_command() {
        let inv = parse(&os(&["help", "simulate"]));
        let Err(d) = inv.request else {
            panic!("expected an error, got {:?}", inv.request);
        };
        assert_eq!(d.code, codes::UNKNOWN_COMMAND);
        assert_eq!(
            d.help.as_deref(),
            Some("did you mean `sim`? Run `rulesmith --help` to see all commands")
        );
    }
}
