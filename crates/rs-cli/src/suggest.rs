//! "did you mean ...?": the closest known name to a mistyped one.
//!
//! clap's own suggestions are not used: they rank by a similarity that
//! often names a far command (`explian` -> `replay`). Here the distance is
//! the number of single-character edits (insert, delete, substitute, swap
//! two neighbours), counted case-insensitively. A name is suggested only
//! when it is clearly the closest one.

/// The candidate closest to `typed`, or `None` when nothing is close or two
/// candidates are equally close.
///
/// Rules, in order:
/// 1. a candidate equal to `typed` up to letter case (`FUZZ` -> `fuzz`);
/// 2. the single candidate with the fewest edits, if the edits are at most
///    1 for names of up to 4 characters and at most 2 for longer ones;
/// 3. the single candidate of 3 or more characters that `typed` starts
///    with, or that starts with `typed` (`simulate` -> `sim`).
pub fn closest<'a>(typed: &str, candidates: &[&'a str]) -> Option<&'a str> {
    let lower = typed.to_lowercase();
    if lower.is_empty() {
        return None;
    }
    if let Some(exact) = candidates
        .iter()
        .find(|c| c.to_lowercase() == lower && **c != typed)
    {
        return Some(exact);
    }
    let mut best: Option<(usize, Vec<&'a str>)> = None;
    for &candidate in candidates {
        let target = candidate.to_lowercase();
        let limit = if target.chars().count() <= 4 { 1 } else { 2 };
        let d = distance(&lower, &target);
        if d == 0 || d > limit {
            continue;
        }
        match &mut best {
            Some((bd, names)) if d == *bd => names.push(candidate),
            Some((bd, _)) if d > *bd => {}
            _ => best = Some((d, vec![candidate])),
        }
    }
    if let Some((_, names)) = best {
        return unique(&names);
    }
    let prefixed: Vec<&'a str> = candidates
        .iter()
        .copied()
        .filter(|c| {
            let c = c.to_lowercase();
            (c.chars().count() >= 3 && lower.starts_with(&c))
                || (lower.chars().count() >= 3 && c.starts_with(&lower))
        })
        .filter(|c| c.to_lowercase() != lower)
        .collect();
    unique(&prefixed)
}

fn unique<'a>(names: &[&'a str]) -> Option<&'a str> {
    match names {
        [one] => Some(one),
        _ => None,
    }
}

/// Optimal string alignment distance over characters.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let width = b.len() + 1;
    let mut d = vec![0usize; (a.len() + 1) * width];
    let at = |i: usize, j: usize| i * width + j;
    for i in 0..=a.len() {
        d[at(i, 0)] = i;
    }
    for j in 0..=b.len() {
        d[at(0, j)] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[at(i - 1, j)] + 1)
                .min(d[at(i, j - 1)] + 1)
                .min(d[at(i - 1, j - 1)] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[at(i - 2, j - 2)] + 1);
            }
            d[at(i, j)] = v;
        }
    }
    d[at(a.len(), b.len())]
}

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
