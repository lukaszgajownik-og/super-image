//! The state of a game instance (section 10.1).

use core::fmt;
use std::collections::VecDeque;
use std::sync::Arc;

use crate::data::{CounterView, Face, Outcome, ParamValue, StateSnapshot, ZoneSnapshot};
use crate::instance::Instance;
use crate::ir::Value;
use crate::rng::Rng;
use crate::rules::Rules;

/// The parts of the state that change during a game. Cloning it is what a
/// cost check and `apply` copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Core {
    /// Component ids of each zone instance, in instance order. Position 0
    /// is the top of an ordered zone; an unordered zone is sorted by id.
    pub(crate) zones: Vec<VecDeque<u32>>,
    /// Value of each counter instance, in instance order.
    pub(crate) counters: Vec<i64>,
    /// The current player, a seat.
    pub(crate) current: u32,
    /// Index of the current step.
    pub(crate) step: u32,
    /// Completed turns.
    pub(crate) turns: i64,
    /// The rules generator (stream 0).
    pub(crate) rng: Rng,
    pub(crate) outcome: Option<Outcome>,
}

/// The state of one game: the rules and params it was created with (shared,
/// immutable) and the zones, counters, current player and step, turns, the
/// rules generator and the outcome.
///
/// A state never changes: [`crate::apply`] returns a new one. Cloning a
/// state shares the rules and copies the rest (E-6; US-110 measures it).
#[derive(Clone)]
pub struct State {
    pub(crate) inst: Arc<Instance>,
    pub(crate) core: Core,
}

impl State {
    /// The rules this game was created from.
    pub fn rules(&self) -> &Rules {
        &self.inst.rules
    }

    /// Number of players.
    pub fn player_count(&self) -> u32 {
        self.inst.n
    }

    /// The seat whose turn it is.
    pub fn current_player(&self) -> u32 {
        self.core.current
    }

    /// The name of the current step.
    pub fn step_name(&self) -> &str {
        self.inst
            .rules
            .0
            .steps
            .get(self.core.step as usize)
            .map_or("", |s| s.name.as_str())
    }

    /// Completed turns (`turns` in the DSL).
    pub fn turns(&self) -> i64 {
        self.core.turns
    }

    /// The four words of the rules generator.
    pub fn rng_state(&self) -> [u64; 4] {
        self.core.rng.state()
    }

    /// Every param with its value for this game, in declaration order.
    pub fn params(&self) -> Vec<(String, ParamValue)> {
        self.inst
            .rules
            .0
            .params
            .iter()
            .zip(&self.inst.params)
            .map(|(p, v)| {
                let v = match v {
                    Value::Bool(b) => ParamValue::Bool(*b),
                    Value::Int(x) => ParamValue::Int(*x),
                    _ => ParamValue::Int(0),
                };
                (p.name.clone(), v)
            })
            .collect()
    }

    /// Number of components of this game instance; ids are 0 to this − 1.
    pub fn component_count(&self) -> u32 {
        u32::try_from(self.inst.comp_face.len()).unwrap_or(u32::MAX)
    }

    /// The face of a component id, or `None` for an unknown id.
    pub fn component_face(&self, id: u32) -> Option<Face> {
        ((id as usize) < self.inst.comp_face.len()).then(|| self.inst.face(id))
    }

    /// The component ids of a zone instance in storage order (section 7.6),
    /// or `None` for an unknown zone or key. Ids are an implementation
    /// detail of the state: never show them to players or bots.
    pub fn zone_ids(&self, zone: &str, key: Option<&crate::ArgValue>) -> Option<Vec<u32>> {
        let c = &self.inst.rules.0;
        let zi = c.zones.iter().position(|z| z.name == zone)?;
        let zone_ir = c.zones.get(zi)?;
        let key = match (zone_ir.per, key) {
            (None, None) => None,
            (Some(k), Some(a)) => {
                let d = self.inst.key_domain(k);
                Some(self.inst.value_of_arg(&d, a)?)
            }
            _ => return None,
        };
        let index = self
            .inst
            .zone_index(u32::try_from(zi).ok()?, zone_ir.per, key)?;
        self.core
            .zones
            .get(index as usize)
            .map(|z| z.iter().copied().collect())
    }

    /// The value of a counter instance, or `None` for an unknown counter
    /// or key.
    pub fn counter(&self, counter: &str, key: Option<&crate::ArgValue>) -> Option<i64> {
        let c = &self.inst.rules.0;
        let ci = c.counters.iter().position(|k| k.name == counter)?;
        let key = match (c.counters.get(ci)?.per, key) {
            (None, None) => None,
            (Some(k), Some(a)) => {
                let d = self.inst.key_domain(k);
                Some(self.inst.value_of_arg(&d, a)?)
            }
            _ => return None,
        };
        let index = self.inst.counter_index(u32::try_from(ci).ok()?, key)?;
        self.core.counters.get(index as usize).copied()
    }

    /// Every part of the state of section 10.1 except the rules, in a fixed
    /// order. US-107 hashes it and US-108 serialises it.
    pub fn snapshot(&self) -> StateSnapshot {
        let c = &self.inst.rules.0;
        let zones = self
            .inst
            .zone_inst
            .iter()
            .enumerate()
            .map(|(i, (z, _))| ZoneSnapshot {
                zone: c
                    .zones
                    .get(*z as usize)
                    .map_or_else(String::new, |x| x.name.clone()),
                key: self
                    .inst
                    .zone_key(u32::try_from(i).unwrap_or(u32::MAX))
                    .map(|v| self.inst.arg_value(v)),
                ids: self
                    .core
                    .zones
                    .get(i)
                    .map(|q| q.iter().copied().collect())
                    .unwrap_or_default(),
            })
            .collect();
        StateSnapshot {
            player_count: self.inst.n,
            params: self.params(),
            zones,
            counters: self.counter_views(),
            current_player: self.core.current,
            step: self.step_name().to_owned(),
            turns: self.core.turns,
            rng: self.core.rng.state(),
            outcome: self.core.outcome.clone(),
        }
    }

    pub(crate) fn counter_views(&self) -> Vec<CounterView> {
        let c = &self.inst.rules.0;
        self.inst
            .counter_inst
            .iter()
            .enumerate()
            .map(|(i, (k, _))| CounterView {
                counter: c
                    .counters
                    .get(*k as usize)
                    .map_or_else(String::new, |x| x.name.clone()),
                key: self
                    .inst
                    .counter_key(u32::try_from(i).unwrap_or(u32::MAX))
                    .map(|v| self.inst.arg_value(v)),
                value: self.core.counters.get(i).copied().unwrap_or(0),
            })
            .collect()
    }
}

/// Two states are equal when they belong to equal game instances (the same
/// compiled rules, compared by identity, the same player count and param
/// values) and every changing part (zones, counters, current player and
/// step, turns, generator, outcome) is equal. Two `new_game` calls with the
/// same rules, player count, seed and overrides give equal states.
impl PartialEq for State {
    fn eq(&self, other: &State) -> bool {
        let same_instance = Arc::ptr_eq(&self.inst, &other.inst)
            || (Arc::ptr_eq(&self.inst.rules.0, &other.inst.rules.0)
                && self.inst.n == other.inst.n
                && self.inst.params == other.inst.params);
        same_instance && self.core == other.core
    }
}

impl Eq for State {}

impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("State")
            .field("game", &self.inst.rules.0.game)
            .field("players", &self.inst.n)
            .field("current_player", &self.core.current)
            .field("step", &self.step_name())
            .field("turns", &self.core.turns)
            .field("outcome", &self.core.outcome)
            .finish_non_exhaustive()
    }
}
