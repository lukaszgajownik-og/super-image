//! The state machine API of section 10 and 12.4: `new_game`,
//! `legal_actions`, `apply`, `observation`, `is_terminal`, `outcome`,
//! `check_invariants`.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::data::{Action, Observation, Outcome, ParamValue, ZoneView};
use crate::error::{ErrorCode, Fault, Operation, RuleError, Run, fault};
use crate::exec::Machine;
use crate::instance::Instance;
use crate::ir::Value;
use crate::observer::{Event, NoObserver, Observer, Phase};
use crate::rng::Rng;
use crate::rules::{OutcomeIr, Rules, Visibility};
use crate::state::{Core, State};
use crate::turn;

/// Creates a game (section 10.2): checks the player count and the param
/// overrides, evaluates the constants, places the components, seeds the
/// rules generator with `seed`, runs `setup` and starts the first turn.
///
/// # Errors
///
/// `E2037` for a player count outside `players`, `E2035` and `E2036` for
/// bad overrides, the instance checks of section 10.2 (`E2014`, `E2028`,
/// `E2032` – `E2034`), and any rule error of `setup`.
pub fn new_game(
    rules: &Rules,
    player_count: u32,
    seed: u64,
    overrides: &BTreeMap<String, ParamValue>,
) -> Result<State, RuleError> {
    new_game_with(rules, player_count, seed, overrides, &mut NoObserver)
}

/// [`new_game`] that reports the events of `setup` to `observer`.
///
/// # Errors
///
/// As [`new_game`].
pub fn new_game_with(
    rules: &Rules,
    player_count: u32,
    seed: u64,
    overrides: &BTreeMap<String, ParamValue>,
    observer: &mut dyn Observer,
) -> Result<State, RuleError> {
    let op = || Operation::NewGame { player_count, seed };
    let inst = Instance::new(rules, player_count, overrides)
        .map_err(|f| RuleError::from_fault(*f, op()))?;
    let mut zones: Vec<VecDeque<u32>> = vec![VecDeque::new(); inst.zone_inst.len()];
    for (zone, ids) in &inst.start {
        if let Some(q) = zones.get_mut(*zone as usize) {
            q.extend(ids.iter().copied());
            // Section 7.6: ascending ids, lowest at the top.
            q.make_contiguous().sort_unstable();
        }
    }
    let counters = inst
        .counter_inst
        .iter()
        .map(|(c, _)| inst.counter_range.get(*c as usize).map_or(0, |r| r.2))
        .collect();
    let mut core = Core {
        zones,
        counters,
        current: 1,
        step: 0,
        turns: 0,
        rng: Rng::rules(seed),
        outcome: None,
    };
    let inst = Arc::new(inst);
    let run = |core: &mut Core, observer: &mut dyn Observer| -> Run<()> {
        let mut m = Machine::new(&inst, None, observer, Phase::Setup);
        let setup = &inst.rules.0.setup;
        let mut frame = vec![Value::Int(0); setup.slots as usize];
        m.exec_block(core, &setup.stmts, &mut frame)?;
        match turn::start_turn(&mut m, core)? {
            Some(step) => {
                core.step = step;
                Ok(())
            }
            None => Err(fault(
                ErrorCode::E3016,
                Default::default(),
                "no step of the first turn can start",
            )),
        }
    };
    run(&mut core, observer).map_err(|f| RuleError::from_fault(*f, op()))?;
    Ok(State { inst, core })
}

/// The legal actions of `player` in canonical order (section 10.3): for
/// each action of the current step's `choose` list, in list order, each
/// combination of parameter values (first parameter slowest) whose
/// `require` holds and whose `cost` can be paid. Empty when the game is
/// over or `player` is not the current player. Bots choose by index into
/// this list (B-7).
///
/// # Errors
///
/// Any rule error other than "cost cannot be paid" while checking a
/// candidate; the error names the candidate.
pub fn legal_actions(state: &State, player: u32) -> Result<Vec<Action>, RuleError> {
    legal_actions_with(state, player, &mut NoObserver)
}

/// [`legal_actions`] that reports the `require` checks and the cost runs
/// to `observer`.
///
/// # Errors
///
/// As [`legal_actions`].
pub fn legal_actions_with(
    state: &State,
    player: u32,
    observer: &mut dyn Observer,
) -> Result<Vec<Action>, RuleError> {
    let core = &state.core;
    if core.outcome.is_some() || player != core.current {
        return Ok(Vec::new());
    }
    let inst = &state.inst;
    let rules = &inst.rules.0;
    let Some(step) = rules.steps.get(core.step as usize) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for &a in &step.choose {
        let Some(combos) = inst.action_combos.get(a as usize) else {
            continue;
        };
        for combo in combos {
            let legal = candidate_legal(inst, core, player, a, combo, observer).map_err(|f| {
                RuleError::from_fault(*f, Operation::LegalActions { player })
                    .with_action(Some(action_of(inst, player, a, combo)))
                    .with_state(state)
            })?;
            if legal {
                out.push(action_of(inst, player, a, combo));
            }
        }
    }
    // US-208: when `out` is empty and the step has `otherwise: a`, the
    // candidates of `a` are checked the same way (section 10.3, step 3).
    Ok(out)
}

/// The action value of a candidate, in the encoding of section 12.1.
fn action_of(inst: &Instance, player: u32, a: u32, combo: &[Value]) -> Action {
    let Some(decl) = inst.rules.0.actions.get(a as usize) else {
        return Action::new(player, "");
    };
    Action {
        player,
        action: decl.name.clone(),
        args: decl
            .params
            .iter()
            .zip(combo)
            .map(|(p, v)| (p.name.clone(), inst.arg_value(*v)))
            .collect(),
    }
}

/// Section 10.3, step 2 for one candidate, as one unit of execution.
fn candidate_legal(
    inst: &Instance,
    core: &Core,
    player: u32,
    a: u32,
    combo: &[Value],
    observer: &mut dyn Observer,
) -> Run<bool> {
    let Some(decl) = inst.rules.0.actions.get(a as usize) else {
        return Ok(false);
    };
    let mut frame = vec![Value::Int(0); decl.slots as usize];
    for (slot, v) in frame.iter_mut().zip(combo) {
        *slot = *v;
    }
    let mut m = Machine::new(inst, Some(player), observer, Phase::LegalityCheck);
    for (index, r) in decl.require.iter().enumerate() {
        let holds = m.boolean(core, r, &mut frame)?;
        if m.obs.active() {
            m.obs.on_event(&Event::Require {
                action: &decl.name,
                index,
                holds,
                span: r.span,
            });
        }
        if !holds {
            return Ok(false);
        }
    }
    if !decl.cost.is_empty() {
        // The cost runs on a copy of the state, with its triggers; only
        // E3001 and E3002 of a cost statement itself make it unpayable.
        let mut copy = core.clone();
        match m.exec_block(&mut copy, &decl.cost, &mut frame) {
            Ok(()) => {}
            Err(f) if !f.in_trigger && matches!(f.code, ErrorCode::E3001 | ErrorCode::E3002) => {
                return Ok(false);
            }
            Err(f) => return Err(f),
        }
    }
    Ok(true)
}

/// Reads an action of section 12.1: the action index and the parameter
/// values in declaration order, or why it is malformed.
fn resolve(inst: &Instance, action: &Action) -> Result<(u32, Vec<Value>), String> {
    let rules = &inst.rules.0;
    let Some(a) = rules.actions.iter().position(|x| x.name == action.action) else {
        return Err(format!("unknown action `{}`", action.action));
    };
    let decl = rules.actions.get(a).ok_or("unknown action")?;
    let domains = inst.action_domains.get(a).ok_or("unknown action")?;
    for (name, _) in &action.args {
        if !decl.params.iter().any(|p| p.name == *name) {
            return Err(format!("action `{}` has no parameter `{name}`", decl.name));
        }
    }
    let mut values = Vec::new();
    for (p, d) in decl.params.iter().zip(domains) {
        let mut found = action.args.iter().filter(|(n, _)| *n == p.name);
        let (Some((_, arg)), None) = (found.next(), found.next()) else {
            return Err(format!(
                "action `{}` needs exactly one argument `{}`",
                decl.name, p.name
            ));
        };
        let Some(v) = inst.value_of_arg(d, arg) else {
            return Err(format!(
                "argument `{}: {arg}` is not a value of the parameter's type",
                p.name
            ));
        };
        values.push(v);
    }
    Ok((u32::try_from(a).unwrap_or(u32::MAX), values))
}

/// Applies an action (section 10.4) and returns the new state; the input
/// state never changes. Runs the cost and the effect with their triggers,
/// advances the turn and checks the end conditions in instance order.
///
/// # Errors
///
/// `E3008` when the game is over, `E3012` for a malformed action (unknown
/// name, missing, extra or ill-typed arguments, a value outside its
/// parameter's range), `E3007` when it is not legal (also for a seat that
/// is not in the game), and
/// any rule error while running it. The error carries the action and the
/// input state.
pub fn apply(state: &State, action: &Action) -> Result<State, RuleError> {
    apply_with(state, action, &mut NoObserver)
}

/// [`apply`] that reports what runs to `observer`.
///
/// # Errors
///
/// As [`apply`].
pub fn apply_with(
    state: &State,
    action: &Action,
    observer: &mut dyn Observer,
) -> Result<State, RuleError> {
    let wrap = |f: Box<Fault>| {
        RuleError::from_fault(*f, Operation::Apply)
            .with_action(Some(action.clone()))
            .with_state(state)
    };
    run_apply(state, action, observer).map_err(wrap)
}

fn run_apply(state: &State, action: &Action, observer: &mut dyn Observer) -> Run<State> {
    let inst = &state.inst;
    let rules = &inst.rules.0;
    let span = Default::default();
    if state.core.outcome.is_some() {
        return Err(fault(ErrorCode::E3008, span, "the game is already over"));
    }
    let (a, values) = resolve(inst, action)
        .map_err(|why| fault(ErrorCode::E3012, span, format!("malformed action: {why}")))?;
    let not_legal = || {
        fault(
            ErrorCode::E3007,
            span,
            format!("action `{action}` is not legal in this state"),
        )
    };
    // Section 10.4: legality is checked for this candidate only, with the
    // rules of section 10.3; a seat outside the game, or not the current
    // one, makes a well-formed action illegal (section 12.1).
    if action.player < 1 || action.player > inst.n {
        return Err(fault(
            ErrorCode::E3007,
            span,
            format!(
                "action `{action}` is not legal: seat {} does not exist in a game of {} players",
                action.player, inst.n
            ),
        ));
    }
    let in_step = rules
        .steps
        .get(state.core.step as usize)
        .is_some_and(|s| s.choose.contains(&a));
    if action.player != state.core.current || !in_step {
        return Err(not_legal());
    }
    if !candidate_legal(inst, &state.core, action.player, a, &values, observer)? {
        return Err(not_legal());
    }
    let decl = rules
        .actions
        .get(a as usize)
        .ok_or_else(|| fault(ErrorCode::E3012, span, "unknown action"))?;
    let mut core = state.core.clone();
    let mut m = Machine::new(inst, Some(action.player), observer, Phase::Apply);
    let mut frame = vec![Value::Int(0); decl.slots as usize];
    for (slot, v) in frame.iter_mut().zip(&values) {
        *slot = *v;
    }
    m.exec_block(&mut core, &decl.cost, &mut frame)?;
    m.exec_block(&mut core, &decl.effect, &mut frame)?;
    let cannot_start = turn::advance(&mut m, &mut core)?;
    end_conditions(&mut m, &mut core, action.player)?;
    if cannot_start && core.outcome.is_none() {
        return Err(fault(
            ErrorCode::E3016,
            span,
            "no step of the next turn can start",
        ));
    }
    Ok(State {
        inst: Arc::clone(inst),
        core,
    })
}

/// Step 4 of section 10.4: the first condition instance that holds ends
/// the game.
fn end_conditions(m: &mut Machine<'_>, core: &mut Core, actor: u32) -> Run<()> {
    let inst = m.inst;
    let rules = &inst.rules.0;
    for (ci, key) in &inst.condition_inst {
        let Some(cond) = rules.conditions.get(*ci as usize) else {
            continue;
        };
        let mut frame = vec![Value::Int(0); cond.slots as usize];
        if let (Some(k), Some(slot)) = (key, frame.first_mut()) {
            *slot = *k;
        }
        m.actor = Some(actor);
        let holds = m.boolean(core, &cond.when, &mut frame)?;
        if m.obs.active() {
            m.obs.on_event(&Event::Condition {
                condition: &cond.name,
                key: key.map(|k| inst.arg_value(k)),
                holds,
            });
        }
        if !holds {
            continue;
        }
        let n = inst.n;
        let ranks: Vec<u32> = match &cond.outcome {
            OutcomeIr::Win(p) => {
                let p = m.player(core, p, &mut frame)?;
                (1..=n).map(|q| if q == p { 1 } else { 2 }).collect()
            }
            OutcomeIr::Lose(p) => {
                let p = m.player(core, p, &mut frame)?;
                (1..=n).map(|q| if q == p { 2 } else { 1 }).collect()
            }
            OutcomeIr::Draw => vec![1; n as usize],
            OutcomeIr::ByScore => by_score(m, core)?,
        };
        core.outcome = Some(Outcome {
            condition: cond.name.clone(),
            key: key.map(|k| inst.arg_value(k)),
            ranks,
        });
        return Ok(());
    }
    Ok(())
}

/// `by_score` (sections 7.12, 10.6): run `final` without triggers, then
/// rank by the `rank_by` counters, competition ranking.
fn by_score(m: &mut Machine<'_>, core: &mut Core) -> Run<Vec<u32>> {
    let inst = m.inst;
    let Some(scoring) = &inst.rules.0.scoring else {
        return Err(fault(
            ErrorCode::E2026,
            Default::default(),
            "`by_score` needs a `scoring` section",
        ));
    };
    m.actor = None;
    m.unit.triggers = false;
    let mut frame = vec![Value::Int(0); scoring.final_block.slots as usize];
    m.exec_block(core, &scoring.final_block.stmts, &mut frame)?;
    let n = inst.n;
    let mut values: Vec<Vec<i64>> = Vec::new();
    for q in 1..=n {
        let mut row = Vec::new();
        for c in &scoring.rank_by {
            let i = inst
                .counter_index(*c, Some(Value::Player(q)))
                .and_then(|i| core.counters.get(i as usize))
                .copied()
                .unwrap_or(0);
            row.push(i);
        }
        values.push(row);
    }
    Ok(values
        .iter()
        .map(|mine| {
            let better = values.iter().filter(|other| *other > mine).count();
            u32::try_from(better).unwrap_or(u32::MAX).saturating_add(1)
        })
        .collect())
}

/// What `player` sees (sections 10.7 and 12.2): every zone's count, the
/// faces of public zones and of `owner` zones of `player`, every counter,
/// param, the current player, step, turns and outcome. Never ids or the
/// rules generator. A seat outside the game sees no `owner` zone.
pub fn observation(state: &State, player: u32) -> Observation {
    let inst = &state.inst;
    let rules = &inst.rules.0;
    let zones = inst
        .zone_inst
        .iter()
        .enumerate()
        .map(|(i, (z, _))| {
            let decl = rules.zones.get(*z as usize);
            let key = inst.zone_key(u32::try_from(i).unwrap_or(u32::MAX));
            let shown = match decl.map(|d| d.visibility) {
                Some(Visibility::Public) => true,
                Some(Visibility::Owner) => key == Some(Value::Player(player)),
                _ => false,
            };
            let ids = state.core.zones.get(i);
            ZoneView {
                zone: decl.map_or_else(String::new, |d| d.name.clone()),
                key: key.map(|k| inst.arg_value(k)),
                count: ids.map_or(0, |q| q.len() as u64),
                components: shown.then(|| {
                    ids.map(|q| q.iter().map(|id| inst.face(*id)).collect())
                        .unwrap_or_default()
                }),
            }
        })
        .collect();
    Observation {
        player,
        player_count: inst.n,
        current_player: state.core.current,
        step: state.step_name().to_owned(),
        turns: state.core.turns,
        params: state.params(),
        zones,
        counters: state.counter_views(),
        outcome: state.core.outcome.clone(),
    }
}

/// `true` exactly when the game is over (section 10.6).
pub fn is_terminal(state: &State) -> bool {
    state.core.outcome.is_some()
}

/// The outcome once the game is over (sections 10.6, 12.3).
pub fn outcome(state: &State) -> Option<&Outcome> {
    state.core.outcome.as_ref()
}

/// The names of the invariants that do not hold, in declaration order
/// (section 7.13). Each invariant is one unit of execution; `apply` never
/// evaluates them, tools do (F-3).
///
/// # Errors
///
/// A rule error while evaluating an invariant, with the operation naming it.
pub fn check_invariants(state: &State) -> Result<Vec<String>, RuleError> {
    let inst = &state.inst;
    let mut out = Vec::new();
    for inv in &inst.rules.0.invariants {
        let mut obs = NoObserver;
        let mut m = Machine::new(inst, None, &mut obs, Phase::Invariant);
        let mut frame = vec![Value::Int(0); inv.slots as usize];
        let holds = m.boolean(&state.core, &inv.expr, &mut frame).map_err(|f| {
            RuleError::from_fault(
                *f,
                Operation::Invariant {
                    name: inv.name.clone(),
                },
            )
            .with_state(state)
        })?;
        if !holds {
            out.push(inv.name.clone());
        }
    }
    Ok(out)
}
