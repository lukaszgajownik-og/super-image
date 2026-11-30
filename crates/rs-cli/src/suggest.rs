//! "did you mean ...?": the closest known name to a mistyped one.
//!
//! clap's own suggestions are not used: they rank by a similarity that
//! often names a far command (`explian` -> `replay`). The rules (edit
//! distance, case, prefixes) are those of the US-004 brief; they live in
//! `rs_dsl::suggest`, so the validator suggests names the same way.

pub use rs_dsl::suggest::{closest, distance};

#[cfg(test)]
mod tests {
    use super::*;

    const COMMANDS: [&str; 11] = [
        "init",
        "translate",
        "check",
        "explain",
        "fuzz",
        "sim",
        "goals",
        "report",
        "replay",
        "run",
        "help",
    ];

    // US-004 D-7: the closest command, never a far one.
    #[test]
    fn us004_closest_command() {
        for (typed, want) in [
            ("explian", Some("explain")),
            ("replya", Some("replay")),
            ("repot", Some("report")),
            ("explain1", Some("explain")),
            ("chekc", Some("check")),
            ("fuz", Some("fuzz")),
            ("simm", Some("sim")),
            ("gaols", Some("goals")),
            ("simulate", Some("sim")),
            ("rn", Some("run")),
            ("FUZZ", Some("fuzz")),
            (" fuzz", Some("fuzz")),
            ("rep", None),
            ("xyzzy", None),
            ("", None),
            ("fuzz", None),
        ] {
            assert_eq!(closest(typed, &COMMANDS), want, "{typed:?}");
        }
    }

    // US-004: options too, case-insensitively.
    #[test]
    fn us004_closest_option() {
        let opts = ["json", "quiet", "verbose", "color", "help", "version"];
        assert_eq!(closest("colour", &opts), Some("color"));
        assert_eq!(closest("JSON", &opts), Some("json"));
        assert_eq!(closest("jsn", &opts), Some("json"));
        assert_eq!(closest("games", &opts), None);
    }

    // US-004
    #[test]
    fn us004_distance() {
        assert_eq!(distance("explian", "explain"), 1);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }
}
