//! "did you mean ...?": the closest known name to a mistyped one, with the
//! distance rules of the US-004 brief (section "Sugestie"). `rulesmith`
//! uses the same function for commands and options, so the CLI and the
//! validator suggest in the same way.

/// The candidate closest to `typed`, or `None` when nothing is close or two
/// candidates are equally close.
///
/// Rules, in order:
/// 1. a candidate equal to `typed` up to letter case (`FUZZ` -> `fuzz`);
/// 2. the single candidate with the fewest edits (insert, delete,
///    substitute, swap two neighbours, counted case-insensitively), if the
///    edits are at most 1 for names of up to 4 characters and at most 2 for
///    longer ones;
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
            Some((bd, names)) if d == *bd => {
                if !names.contains(&candidate) {
                    names.push(candidate);
                }
            }
            Some((bd, _)) if d > *bd => {}
            _ => best = Some((d, vec![candidate])),
        }
    }
    if let Some((_, names)) = best {
        return unique(&names);
    }
    let mut prefixed: Vec<&'a str> = candidates
        .iter()
        .copied()
        .filter(|c| {
            let c = c.to_lowercase();
            (c.chars().count() >= 3 && lower.starts_with(&c))
                || (lower.chars().count() >= 3 && c.starts_with(&lower))
        })
        .filter(|c| c.to_lowercase() != lower)
        .collect();
    prefixed.dedup();
    unique(&prefixed)
}

fn unique<'a>(names: &[&'a str]) -> Option<&'a str> {
    match names {
        [one] => Some(one),
        _ => None,
    }
}

/// Optimal string alignment distance over characters, row by row.
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    // Rows i - 2, i - 1 and i of the table, indexed by j.
    let mut before: Vec<usize> = Vec::new();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut prev_char: Option<char> = None;
    for (i, &ca) in a.iter().enumerate() {
        let mut row = Vec::with_capacity(b.len().saturating_add(1));
        row.push(i.saturating_add(1));
        let mut left_char: Option<char> = None;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let up = prev.get(j.saturating_add(1)).copied().unwrap_or(usize::MAX);
            let left = row.get(j).copied().unwrap_or(usize::MAX);
            let diag = prev.get(j).copied().unwrap_or(usize::MAX);
            let mut v = up
                .saturating_add(1)
                .min(left.saturating_add(1))
                .min(diag.saturating_add(cost));
            if prev_char == Some(cb) && left_char == Some(ca) {
                let swap = j
                    .checked_sub(1)
                    .and_then(|k| before.get(k))
                    .copied()
                    .unwrap_or(usize::MAX);
                v = v.min(swap.saturating_add(1));
            }
            row.push(v);
            left_char = Some(cb);
        }
        before = prev;
        prev = row;
        prev_char = Some(ca);
    }
    prev.last().copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-104 D-7: the distance rules of the US-004 brief.
    #[test]
    fn us104_distance_and_closest() {
        assert_eq!(distance("taknen", "taken"), 1);
        assert_eq!(distance("tkae", "take"), 1);
        assert_eq!(distance("abc", "abc"), 0);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(
            closest("taknen", &["supply", "heap", "taken"]),
            Some("taken")
        );
        assert_eq!(closest("max_turn", &["max_turns"]), Some("max_turns"));
        assert_eq!(closest("discard_pile", &["box", "pile", "battle"]), None);
        assert_eq!(closest("simulate", &["sim", "fuzz"]), Some("sim"));
        assert_eq!(closest("FUZZ", &["fuzz"]), Some("fuzz"));
        assert_eq!(closest("ab", &["ac", "ad"]), None);
        assert_eq!(closest("", &["a"]), None);
    }
}
