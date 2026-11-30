//! The turn flow of section 10.10: the one place that chooses the next step.
//!
//! In v0 a step has no guard and does not repeat, so the steps follow one
//! another and the turn ends after the last one. US-208 adds `when:`,
//! `repeat:` and the `turn_end` triggers here, and `otherwise:` in
//! [`crate::engine`]: the rest of the engine only calls [`start_turn`] and
//! [`advance`].

use crate::error::{ErrorCode, Run, fault};
use crate::exec::Machine;
use crate::state::Core;

/// Whether step `step` holds for the current player (section 10.10). In v0
/// every step holds; US-208 evaluates its `when:` here with `actor` bound
/// to the current player.
fn holds(m: &mut Machine<'_>, _core: &Core, step: usize) -> Run<bool> {
    Ok(step < m.inst.rules.0.steps.len())
}

/// Step 3 of section 10.10: the first step that holds for the current
/// player, or `None` when the turn cannot start.
pub(crate) fn start_turn(m: &mut Machine<'_>, core: &Core) -> Run<Option<u32>> {
    let count = m.inst.rules.0.steps.len();
    for step in 0..count {
        if holds(m, core, step)? {
            return Ok(u32::try_from(step).ok());
        }
    }
    Ok(None)
}

/// Steps 1 to 3 of section 10.10 after an action. Returns `true` when the
/// next turn cannot start; `apply` decides after the end conditions whether
/// that is `E3016`.
pub(crate) fn advance(m: &mut Machine<'_>, core: &mut Core) -> Run<bool> {
    let count = m.inst.rules.0.steps.len();
    // 1. The next step in the turn: the steps after the current one, in
    // order (US-208: the current step first when it repeats).
    let mut next = (core.step as usize).saturating_add(1);
    while next < count {
        if holds(m, core, next)? {
            core.step = u32::try_from(next).unwrap_or(0);
            return Ok(false);
        }
        next = next.saturating_add(1);
    }
    // 2. The end of the turn: `turns` grows, then (US-208) the `turn_end`
    // triggers fire with `actor` = the player whose turn ended, then the
    // next seat becomes the current player.
    core.turns = core.turns.checked_add(1).ok_or_else(|| {
        fault(
            ErrorCode::E3003,
            Default::default(),
            "integer overflow of `turns`",
        )
    })?;
    let n = m.inst.n;
    core.current = core
        .current
        .checked_rem(n)
        .and_then(|r| r.checked_add(1))
        .unwrap_or(1);
    // 3. The start of the next turn.
    match start_turn(m, core)? {
        Some(step) => {
            core.step = step;
            Ok(false)
        }
        None => {
            core.step = 0;
            Ok(true)
        }
    }
}
