//! Reading the raw arguments without clap.
//!
//! Some decisions are needed before or around clap's parse: whether the
//! output is JSON even when parsing fails, which token is the command, and
//! which global flags a planned command's catch-all argument swallowed.
//! Every one of them goes through [`scan`], and [`scan`] knows the flags only
//! from the clap definition ([`flags`]), so the scanner and the parser cannot
//! disagree about which flags exist and which take a value.

use std::ffi::OsString;
use std::sync::OnceLock;

use crate::cli;
use crate::color::ColorChoice;

/// A flag of `rulesmith`, as the clap definition declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagSpec {
    /// Long name without `--`.
    pub long: String,
    /// Short name without `-`.
    pub short: Option<char>,
    /// Whether the flag takes a value (`--color <WHEN>`).
    pub takes_value: bool,
    /// Whether the flag also works after the command name.
    pub global: bool,
}

/// The flags of the `rulesmith` command itself, in definition order.
pub fn flags() -> &'static [FlagSpec] {
    static FLAGS: OnceLock<Vec<FlagSpec>> = OnceLock::new();
    FLAGS.get_or_init(|| {
        cli::command()
            .get_arguments()
            .filter_map(|a| {
                Some(FlagSpec {
                    long: a.get_long()?.to_owned(),
                    short: a.get_short(),
                    takes_value: a.get_action().takes_values(),
                    global: a.is_global_set(),
                })
            })
            .collect()
    })
}

/// The flags of every command, by command name, as the clap definition
/// declares them (`check --ast`, later `sim --seed <N>`). They count only
/// after the command name.
pub fn command_flags(command: &str) -> &'static [FlagSpec] {
    static FLAGS: OnceLock<Vec<(String, Vec<FlagSpec>)>> = OnceLock::new();
    let all = FLAGS.get_or_init(|| {
        cli::command()
            .get_subcommands()
            .map(|sub| {
                let flags = sub
                    .get_arguments()
                    .filter(|a| !a.is_global_set())
                    .filter_map(|a| {
                        Some(FlagSpec {
                            long: a.get_long()?.to_owned(),
                            short: a.get_short(),
                            takes_value: a.get_action().takes_values(),
                            global: false,
                        })
                    })
                    .collect();
                (sub.get_name().to_owned(), flags)
            })
            .collect()
    });
    all.iter()
        .find(|(name, _)| name == command)
        .map_or(&[], |(_, flags)| flags.as_slice())
}

/// The flags of `rulesmith` (`at_command == false`) or of a command
/// (`at_command == true`, global flags only), as `--name`, in help order.
pub fn option_names(at_command: bool) -> Vec<String> {
    flags()
        .iter()
        .filter(|f| f.global || !at_command)
        .map(|f| format!("--{}", f.long))
        .collect()
}

/// What one raw argument is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A known long flag: `--json`, `--color never` (two tokens) or
    /// `--color=never`.
    Long {
        /// The flag.
        flag: &'static FlagSpec,
        /// Its value, if one was given.
        value: Option<String>,
    },
    /// A cluster of known short flags such as `-qv`.
    Shorts(Vec<&'static FlagSpec>),
    /// The value of the preceding flag.
    Value,
    /// `--`: everything after it is an argument.
    End,
    /// Anything else: the command, an argument, or an unknown flag.
    Other,
}

/// One raw argument and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Position in the arguments.
    pub index: usize,
    /// Its kind.
    pub kind: Kind,
}

impl Token {
    /// Whether this token is a global flag (or its value) that a planned
    /// command must hand back to the parser.
    fn is_global(&self) -> bool {
        match &self.kind {
            Kind::Long { flag, .. } => flag.global,
            Kind::Shorts(flags) => flags.iter().all(|f| f.global),
            _ => false,
        }
    }
}

/// Where [`scan`] looks flags up: the flags of `rulesmith` and those of
/// each command.
#[derive(Clone, Copy)]
struct Known {
    root: &'static [FlagSpec],
    of_command: fn(&str) -> &'static [FlagSpec],
}

impl Known {
    /// A flag of `rulesmith`, or of `command` once its name was seen.
    fn long(self, name: &str, command: Option<&str>) -> Option<&'static FlagSpec> {
        self.root
            .iter()
            .chain(command.map(self.of_command).unwrap_or_default())
            .find(|f| f.long == name)
    }

    fn short(self, c: char, command: Option<&str>) -> Option<&'static FlagSpec> {
        self.root
            .iter()
            .chain(command.map(self.of_command).unwrap_or_default())
            .find(|f| f.short == Some(c))
    }
}

/// Whether a token can be the separate value of a flag. Like clap, a token
/// starting with `-` is never taken as a value, so `--color --json` is a
/// missing value followed by `--json`.
fn can_be_value(arg: &str) -> bool {
    !arg.starts_with('-')
}

/// Classifies the arguments up to and including the first `--`.
pub fn scan(args: &[OsString]) -> Vec<Token> {
    scan_with(
        args,
        Known {
            root: flags(),
            of_command: command_flags,
        },
    )
}

fn scan_with(args: &[OsString], known: Known) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut i = 0;
    // The command name, once seen: its own flags (and their values) count
    // from there on.
    let mut command: Option<String> = None;
    while let Some(raw) = args.get(i) {
        let command_name = command.as_deref();
        let arg = raw.to_string_lossy();
        let mut kind = Kind::Other;
        let mut consumes_next = false;
        if arg == "--" {
            tokens.push(Token {
                index: i,
                kind: Kind::End,
            });
            break;
        } else if let Some(body) = arg.strip_prefix("--") {
            let (name, inline) = match body.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (body, None),
            };
            if let Some(flag) = known.long(name, command_name) {
                let value = match inline {
                    Some(v) => Some(v),
                    None if flag.takes_value => {
                        let next = args.get(i + 1).map(|n| n.to_string_lossy());
                        match next {
                            Some(n) if can_be_value(&n) => {
                                consumes_next = true;
                                Some(n.into_owned())
                            }
                            _ => None,
                        }
                    }
                    None => None,
                };
                kind = Kind::Long { flag, value };
            }
        } else if let Some(body) = arg.strip_prefix('-').filter(|b| !b.is_empty()) {
            let shorts: Option<Vec<&'static FlagSpec>> =
                body.chars().map(|c| known.short(c, command_name)).collect();
            if let Some(shorts) = shorts {
                // A value-taking short flag would take the rest of the
                // cluster or the next token; none exists yet.
                consumes_next = shorts.last().is_some_and(|f| f.takes_value)
                    && args
                        .get(i + 1)
                        .is_some_and(|n| can_be_value(&n.to_string_lossy()));
                kind = Kind::Shorts(shorts);
            }
        }
        if command.is_none() && kind == Kind::Other && !arg.starts_with('-') {
            command = Some(arg.into_owned());
        }
        tokens.push(Token { index: i, kind });
        if consumes_next {
            i += 1;
            tokens.push(Token {
                index: i,
                kind: Kind::Value,
            });
        }
        i += 1;
    }
    tokens
}

/// Position of the command name: the first token before `--` that is
/// neither a flag nor a flag's value. `-x` style unknown flags are skipped.
pub fn command_index(args: &[OsString]) -> Option<usize> {
    scan(args)
        .into_iter()
        .take_while(|t| t.kind != Kind::End)
        .find(|t| {
            t.kind == Kind::Other
                && args
                    .get(t.index)
                    .is_some_and(|a| !a.to_string_lossy().starts_with('-'))
        })
        .map(|t| t.index)
}

/// Moves a command that follows `--` in front of it: `rulesmith -- fuzz x`
/// means `rulesmith fuzz -- x`, because `--` only ends the flags.
pub fn normalize(args: &[OsString]) -> Vec<OsString> {
    if command_index(args).is_some() {
        return args.to_vec();
    }
    let end = scan(args)
        .into_iter()
        .find(|t| t.kind == Kind::End)
        .map(|t| t.index);
    let Some(end) = end else {
        return args.to_vec();
    };
    match args.get(end + 1) {
        Some(next) if !next.to_string_lossy().starts_with('-') => {
            let mut out: Vec<OsString> = args.iter().take(end).cloned().collect();
            out.push(next.clone());
            out.push(OsString::from("--"));
            out.extend(args.iter().skip(end + 2).cloned());
            out
        }
        _ => args.to_vec(),
    }
}

/// Global flags of the raw arguments before `--`, read without clap. Used
/// when parsing fails, so a usage error still honours `--json` and
/// `--color`. A flag with an invalid value (`--json=1`, `--color sometimes`)
/// does not count.
pub fn prescan(args: &[OsString]) -> cli::GlobalOptions {
    let mut options = cli::GlobalOptions::default();
    for token in scan(args) {
        match token.kind {
            Kind::Long { flag, value } => match (flag.long.as_str(), value) {
                (cli::ID_JSON, None) => options.json = true,
                (cli::ID_QUIET, None) => options.quiet = true,
                (cli::ID_VERBOSE, None) => options.verbose = true,
                (cli::ID_COLOR, Some(v)) => {
                    if let Some(choice) = ColorChoice::parse(&v) {
                        options.color = choice;
                    }
                }
                _ => {}
            },
            Kind::Shorts(shorts) => {
                for flag in shorts {
                    match flag.long.as_str() {
                        cli::ID_QUIET => options.quiet = true,
                        cli::ID_VERBOSE => options.verbose = true,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    options
}

/// The global flags (with their values) among the arguments that follow the
/// command name, which a planned command's catch-all argument swallows.
pub fn stub_global_flags(args: &[OsString]) -> Vec<OsString> {
    let Some(start) = command_index(args) else {
        return Vec::new();
    };
    let tokens = scan(args);
    let mut out = Vec::new();
    let mut keep_value = false;
    for token in tokens.iter().filter(|t| t.index > start) {
        let keep = match token.kind {
            Kind::Value => keep_value,
            _ => token.is_global(),
        };
        keep_value = keep && token.kind != Kind::Value;
        if keep && let Some(arg) = args.get(token.index) {
            out.push(arg.clone());
        }
    }
    out
}

/// Where `flag` (a long name such as `--quiet`) first appears among `args`
/// before `--`, as its long form or inside a cluster of short flags:
/// (argument index, character index).
pub fn position(args: &[OsString], flag: &str) -> Option<(usize, usize)> {
    let long = flag.strip_prefix("--")?;
    scan(args).into_iter().find_map(|t| match t.kind {
        Kind::Long { flag, .. } if flag.long == long => Some((t.index, 0)),
        Kind::Shorts(shorts) => shorts
            .iter()
            .position(|f| f.long == long)
            .map(|j| (t.index, j)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    // US-004: the scanner knows the flags from the clap definition.
    #[test]
    fn us004_flags_come_from_clap() {
        let names: Vec<(&str, bool, bool)> = flags()
            .iter()
            .map(|f| (f.long.as_str(), f.takes_value, f.global))
            .collect();
        assert_eq!(
            names,
            [
                ("json", false, true),
                ("quiet", false, true),
                ("verbose", false, true),
                ("color", true, true),
                ("help", false, true),
                ("version", false, false),
            ]
        );
        assert_eq!(
            option_names(true),
            ["--json", "--quiet", "--verbose", "--color", "--help"]
        );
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
        assert!(!prescan(&os(&["--json=1", "fuzz"])).json);
    }

    // US-004: a flag missing its value does not swallow the next flag.
    #[test]
    fn us004_value_never_starts_with_dash() {
        assert!(prescan(&os(&["--color", "--json", "fuzz"])).json);
        assert!(prescan(&os(&["fuzz", "--color", "--json"])).json);
        assert_eq!(command_index(&os(&["--color", "--json", "fuzz"])), Some(2));
        assert_eq!(command_index(&os(&["--color", "never", "fuzz"])), Some(2));
    }

    // US-004: planned commands keep global flags that follow other arguments.
    #[test]
    fn us004_stub_global_flags() {
        assert_eq!(
            stub_global_flags(&os(&[
                "--json", "fuzz", "a", "--json", "--color", "x", "-x", "-q", "--json=1", "--", "-v"
            ])),
            os(&["--json", "--color", "x", "-q", "--json=1"])
        );
        assert_eq!(
            stub_global_flags(&os(&["fuzz", "--color", "--json"])),
            os(&["--color", "--json"])
        );
        // `-V` works only before the command.
        assert_eq!(stub_global_flags(&os(&["fuzz", "-V", "-qV"])), os(&[]));
    }

    // US-104: the flags of a command are known after its name, and only
    // there; a value-taking one keeps its value from being read as an
    // argument or a flag.
    #[test]
    fn us104_command_flags() {
        let ast: Vec<&str> = command_flags("check")
            .iter()
            .map(|f| f.long.as_str())
            .collect();
        assert_eq!(ast, ["ast"]);
        assert!(command_flags("fuzz").is_empty());
        let tokens = scan(&os(&["check", "--ast", "x"]));
        assert!(matches!(&tokens[1].kind, Kind::Long { flag, .. } if flag.long == "ast"));
        let tokens = scan(&os(&["--ast", "check"]));
        assert_eq!(tokens[0].kind, Kind::Other);
        assert_eq!(command_index(&os(&["check", "--ast", "x"])), Some(0));
    }

    // US-104: a value-taking command flag (as `sim --seed <N>` will be)
    // consumes its value, so a value `--json` is not taken as `--json`.
    #[test]
    fn us104_value_of_a_command_flag() {
        fn sim_flags(command: &str) -> &'static [FlagSpec] {
            static SEED: OnceLock<Vec<FlagSpec>> = OnceLock::new();
            let seed = SEED.get_or_init(|| {
                vec![FlagSpec {
                    long: "seed".into(),
                    short: Some('s'),
                    takes_value: true,
                    global: false,
                }]
            });
            if command == "sim" { seed } else { &[] }
        }
        let known = Known {
            root: flags(),
            of_command: sim_flags,
        };
        let tokens = scan_with(&os(&["sim", "--seed", "7", "x"]), known);
        assert!(
            matches!(&tokens[1].kind, Kind::Long { flag, value: Some(v) } if flag.long == "seed" && v == "7")
        );
        assert_eq!(tokens[2].kind, Kind::Value);
        assert_eq!(tokens[3].kind, Kind::Other);
        let tokens = scan_with(&os(&["sim", "-s", "7"]), known);
        assert_eq!(tokens[2].kind, Kind::Value);
        // Before the command, `--seed` is unknown and takes nothing.
        let tokens = scan_with(&os(&["--seed", "7", "sim"]), known);
        assert_eq!(tokens[0].kind, Kind::Other);
        // A missing value does not swallow the next flag.
        let tokens = scan_with(&os(&["sim", "--seed", "--json"]), known);
        assert!(matches!(&tokens[2].kind, Kind::Long { flag, .. } if flag.long == "json"));
    }

    // US-004: positions for E0005.
    #[test]
    fn us004_position() {
        let args = os(&["-v", "fuzz", "-xq"]);
        assert_eq!(position(&args, "--verbose"), Some((0, 0)));
        assert_eq!(position(&args, "--quiet"), None);
        assert_eq!(position(&os(&["-vq"]), "--quiet"), Some((0, 1)));
    }
}
