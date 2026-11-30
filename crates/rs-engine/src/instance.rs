//! One game instance: compiled rules with params and a player count fixed
//! (section 10.2, steps 1 to 3).
//!
//! The instance holds everything that depends on params and the player
//! count but not on the course of the game: the value domains of types,
//! component faces and ids, the layout of zone and counter instances,
//! counter ranges, trigger and condition instances. It is immutable and
//! shared by every state of the game (`Arc`), so copying a state copies
//! only zones, counters and a few words (E-6).

use std::collections::BTreeMap;

use rs_dsl::Span;

use crate::data::{ArgValue, Face, ParamValue};
use crate::error::{ErrorCode, Run, fault};
use crate::exec::{binary, checked_neg};
use crate::ir::{Ex, ExKind, KeyTy, TypeIr, Value};
use crate::rules::{EmptiedKey, ParamKind, Rules, SymKind, within_53};

/// Most components of one game instance (section 7.4, `E2033`).
pub const MAX_COMPONENTS: u64 = 1_048_576;

/// Most parameter combinations of one action (section 7.9, `E2028`).
pub const MAX_ACTION_COMBINATIONS: u64 = 65_536;

/// Most cells of one grid (section 10.2, `E2048`), so that a huge `width`
/// or `height` is an error, not an allocation that exhausts memory (N-8).
pub const MAX_GRID_CELLS: u64 = 1_048_576;

/// Most zone instances, and most counter instances, of one game instance
/// (section 10.2, `E2049`), for the same reason.
pub const MAX_INSTANCES: u64 = 1_048_576;

/// The values of a finite type or of a set, in canonical order (section
/// 6.4), without materialising ranges.
#[derive(Clone, Debug)]
pub(crate) enum Domain {
    Bool,
    /// `lo` to `hi`, empty when `lo > hi`.
    Range(i64, i64),
    Players(u32),
    /// An enum, node or edge type with this many values.
    Sym(u32, u32),
    /// Cells of a grid, row-major.
    Cells {
        grid: u32,
        w: i64,
        h: i64,
    },
    List(Vec<Value>),
}

impl Domain {
    /// Number of elements.
    pub(crate) fn len(&self) -> u128 {
        match self {
            Domain::Bool => 2,
            Domain::Range(lo, hi) => {
                if lo > hi {
                    0
                } else {
                    // At most 2^64, which u128 holds.
                    i128::from(*hi)
                        .checked_sub(i128::from(*lo))
                        .and_then(|d| d.checked_add(1))
                        .and_then(|d| u128::try_from(d).ok())
                        .unwrap_or(0)
                }
            }
            Domain::Players(n) => u128::from(*n),
            Domain::Sym(_, n) => u128::from(*n),
            Domain::Cells { w, h, .. } => u128::try_from(i128::from(*w))
                .ok()
                .zip(u128::try_from(i128::from(*h)).ok())
                .and_then(|(w, h)| w.checked_mul(h))
                .unwrap_or(0),
            Domain::List(v) => v.len() as u128,
        }
    }

    /// The element at position `i` (from 0).
    pub(crate) fn nth(&self, i: u128) -> Option<Value> {
        if i >= self.len() {
            return None;
        }
        match self {
            Domain::Bool => Some(Value::Bool(i == 1)),
            Domain::Range(lo, _) => {
                let v = i128::from(*lo).checked_add(i128::try_from(i).ok()?)?;
                Some(Value::Int(i64::try_from(v).ok()?))
            }
            Domain::Players(_) => Some(Value::Player(u32::try_from(i).ok()?.checked_add(1)?)),
            Domain::Sym(ty, _) => Some(Value::Sym {
                ty: *ty,
                idx: u32::try_from(i).ok()?,
            }),
            Domain::Cells { grid, w, .. } => {
                let w = u128::try_from(i128::from(*w)).ok()?;
                let x = i.checked_rem(w)?.checked_add(1)?;
                let y = i.checked_div(w)?.checked_add(1)?;
                Some(Value::Cell {
                    grid: *grid,
                    x: i64::try_from(x).ok()?,
                    y: i64::try_from(y).ok()?,
                })
            }
            Domain::List(v) => v.get(usize::try_from(i).ok()?).copied(),
        }
    }

    /// The position of `v`, if it belongs to the domain.
    pub(crate) fn index_of(&self, v: Value) -> Option<u128> {
        let i = match (self, v) {
            (Domain::Bool, Value::Bool(b)) => u128::from(b),
            (Domain::Range(lo, hi), Value::Int(x)) if *lo <= x && x <= *hi => {
                u128::try_from(i128::from(x).checked_sub(i128::from(*lo))?).ok()?
            }
            (Domain::Players(n), Value::Player(p)) if p >= 1 && p <= *n => {
                u128::from(p.checked_sub(1)?)
            }
            (Domain::Sym(ty, n), Value::Sym { ty: t, idx }) if *ty == t && idx < *n => {
                u128::from(idx)
            }
            (Domain::Cells { grid, w, h }, Value::Cell { grid: g, x, y })
                if *grid == g && (1..=*w).contains(&x) && (1..=*h).contains(&y) =>
            {
                let row = i128::from(y.checked_sub(1)?).checked_mul(i128::from(*w))?;
                u128::try_from(row.checked_add(i128::from(x.checked_sub(1)?))?).ok()?
            }
            (Domain::List(list), v) => list.iter().position(|x| *x == v)? as u128,
            _ => return None,
        };
        Some(i)
    }
}

/// One face of a component kind: the kind and its field values.
#[derive(Debug)]
pub(crate) struct FaceInst {
    pub(crate) kind: u32,
    pub(crate) values: Vec<Value>,
}

/// A trigger instance and the zone instance its `emptied` event watches.
#[derive(Debug)]
pub(crate) struct TriggerInst {
    pub(crate) trigger: u32,
    pub(crate) key: Option<Value>,
    pub(crate) watch: u32,
}

#[derive(Debug)]
pub(crate) struct Instance {
    pub(crate) rules: Rules,
    pub(crate) n: u32,
    pub(crate) params: Vec<Value>,
    pub(crate) grid_size: Vec<(i64, i64)>,
    pub(crate) faces: Vec<FaceInst>,
    /// Component id to face index.
    pub(crate) comp_face: Vec<u32>,
    /// First instance index of each zone.
    pub(crate) zone_base: Vec<u32>,
    /// Zone and key index of each zone instance, in instance order.
    pub(crate) zone_inst: Vec<(u32, u32)>,
    pub(crate) counter_base: Vec<u32>,
    pub(crate) counter_inst: Vec<(u32, u32)>,
    /// Range and default of each counter.
    pub(crate) counter_range: Vec<(i64, i64, i64)>,
    /// For each action, the domain of each parameter.
    pub(crate) action_domains: Vec<Vec<Domain>>,
    /// For each action, every combination of parameter values in canonical
    /// order (section 10.3): the candidates.
    pub(crate) action_combos: Vec<Vec<Vec<Value>>>,
    pub(crate) trigger_inst: Vec<TriggerInst>,
    pub(crate) condition_inst: Vec<(u32, Option<Value>)>,
    /// Start zone instance and component ids of each kind.
    pub(crate) start: Vec<(u32, Vec<u32>)>,
}

fn to_u32(v: u128, code: ErrorCode, span: Span, what: &str) -> Run<u32> {
    u32::try_from(v).map_err(|_| fault(code, span, format!("too many {what}")))
}

impl Instance {
    /// Section 10.2, steps 1 to 3 without filling zones.
    pub(crate) fn new(
        rules: &Rules,
        player_count: u32,
        overrides: &BTreeMap<String, ParamValue>,
    ) -> Run<Instance> {
        let c = &rules.0;
        let (lo, hi) = c.players;
        if player_count < lo || player_count > hi {
            let range = if lo == hi {
                format!("{lo}")
            } else {
                format!("{lo} to {hi}")
            };
            return Err(fault(
                ErrorCode::E2037,
                Span::default(),
                format!(
                    "player count {player_count} is not allowed: use a player count in `{range}`"
                ),
            ));
        }
        let mut params: Vec<Value> = c.params.iter().map(|p| param_value(p.default)).collect();
        for (name, value) in overrides {
            let Some(i) = c.params.iter().position(|p| p.name == *name) else {
                return Err(fault(
                    ErrorCode::E2035,
                    Span::default(),
                    format!("unknown parameter `{name}` in override"),
                ));
            };
            let ok = match (c.params.get(i).map(|p| p.kind), value) {
                (Some(ParamKind::Bool), ParamValue::Bool(_)) => true,
                (Some(ParamKind::Int { min, max }), ParamValue::Int(v)) => *v >= min && *v <= max,
                _ => false,
            };
            if !ok {
                let ty = match c.params.get(i).map(|p| p.kind) {
                    Some(ParamKind::Int { min, max }) => format!("int {min} to {max}"),
                    _ => "bool".to_owned(),
                };
                return Err(fault(
                    ErrorCode::E2036,
                    Span::default(),
                    format!("override `{name} = {value}` is not a value of `{ty}`"),
                ));
            }
            if let Some(slot) = params.get_mut(i) {
                *slot = param_value(*value);
            }
        }
        let mut inst = Instance {
            rules: rules.clone(),
            n: player_count,
            params,
            grid_size: Vec::new(),
            faces: Vec::new(),
            comp_face: Vec::new(),
            zone_base: Vec::new(),
            zone_inst: Vec::new(),
            counter_base: Vec::new(),
            counter_inst: Vec::new(),
            counter_range: Vec::new(),
            action_domains: Vec::new(),
            action_combos: Vec::new(),
            trigger_inst: Vec::new(),
            condition_inst: Vec::new(),
            start: Vec::new(),
        };

        // Grids first: cell types are key types of zones and counters.
        for g in &c.grids {
            let w = inst.const_int(&g.width)?;
            let h = inst.const_int(&g.height)?;
            let cells = u64::try_from(w)
                .ok()
                .zip(u64::try_from(h).ok())
                .and_then(|(w, h)| w.checked_mul(h));
            if w < 1 || h < 1 {
                return Err(fault(
                    ErrorCode::E2032,
                    g.width.span,
                    format!(
                        "invalid size {w} × {h} of the grid of `{}`: use `width` and `height` of at least 1",
                        g.cell
                    ),
                ));
            }
            if cells.is_none_or(|n| n > MAX_GRID_CELLS) {
                return Err(fault(
                    ErrorCode::E2048,
                    g.width.span,
                    format!(
                        "the grid of `{}` has {w} × {h} cells, at most {MAX_GRID_CELLS} are allowed",
                        g.cell
                    ),
                ));
            }
            inst.grid_size.push((w, h));
        }

        // Counters: ranges and defaults (section 7.4).
        for k in &c.counters {
            let min = inst.const_int(&k.min)?;
            let max = inst.const_int(&k.max)?;
            let default = inst.const_int(&k.default)?;
            if min > max || !within_53(min) || !within_53(max) {
                return Err(fault(
                    ErrorCode::E2014,
                    k.span,
                    format!("counter `{}`: invalid range `{min} to {max}`", k.name),
                ));
            }
            if default < min || default > max {
                return Err(fault(
                    ErrorCode::E2014,
                    k.default.span,
                    format!(
                        "counter `{}`: default {default} is outside `{min} to {max}`",
                        k.name
                    ),
                ));
            }
            inst.counter_range.push((min, max, default));
        }

        // Layout of zone and counter instances (section 6.4).
        let mut total: u128 = 0;
        for z in &c.zones {
            let count = match z.per {
                Some(k) => inst.key_domain(k).len(),
                None => 1,
            };
            inst.zone_base.push(to_u32(
                total,
                ErrorCode::E2049,
                Span::default(),
                "zone instances",
            )?);
            total = total.saturating_add(count);
            if total > u128::from(MAX_INSTANCES) {
                return Err(fault(
                    ErrorCode::E2049,
                    Span::default(),
                    format!("too many zone instances: at most {MAX_INSTANCES}"),
                ));
            }
            let zi = to_u32(
                inst.zone_base.len().saturating_sub(1) as u128,
                ErrorCode::E2049,
                Span::default(),
                "zones",
            )?;
            let mut key: u128 = 0;
            while key < count {
                inst.zone_inst.push((
                    zi,
                    to_u32(key, ErrorCode::E2049, Span::default(), "zone instances")?,
                ));
                key = key.saturating_add(1);
            }
        }
        let mut total: u128 = 0;
        for (ci, k) in c.counters.iter().enumerate() {
            let count = match k.per {
                Some(key) => inst.key_domain(key).len(),
                None => 1,
            };
            inst.counter_base.push(to_u32(
                total,
                ErrorCode::E2049,
                k.span,
                "counter instances",
            )?);
            total = total.saturating_add(count);
            if total > u128::from(MAX_INSTANCES) {
                return Err(fault(
                    ErrorCode::E2049,
                    k.span,
                    format!("too many counter instances: at most {MAX_INSTANCES}"),
                ));
            }
            let ci = to_u32(ci as u128, ErrorCode::E2049, k.span, "counters")?;
            let mut key: u128 = 0;
            while key < count {
                inst.counter_inst.push((
                    ci,
                    to_u32(key, ErrorCode::E2049, k.span, "counter instances")?,
                ));
                key = key.saturating_add(1);
            }
        }

        // Components: faces, copies, ids, start zones (section 7.4).
        let mut next_id: u64 = 0;
        for (ki, kind) in c.kinds.iter().enumerate() {
            let ki = to_u32(
                ki as u128,
                ErrorCode::E2033,
                kind.start.span,
                "component kinds",
            )?;
            let mut domains = Vec::new();
            let mut faces_total: u128 = 1;
            for f in &kind.fields {
                let d = inst.type_domain(&f.ty, kind.start.span)?;
                faces_total = faces_total.saturating_mul(d.len());
                domains.push(d);
            }
            if faces_total > u128::from(MAX_COMPONENTS) {
                return Err(fault(
                    ErrorCode::E2033,
                    kind.start.span,
                    format!(
                        "too many components: `{}` has {faces_total} faces, at most {MAX_COMPONENTS} components are allowed",
                        kind.name
                    ),
                ));
            }
            let copies = match &kind.copies {
                Some(e) => inst.const_int(e)?,
                None => 1,
            };
            if copies < 0 {
                return Err(fault(
                    ErrorCode::E2034,
                    kind.copies.as_ref().map_or(kind.start.span, |e| e.span),
                    format!(
                        "`copies` of `{}` is {copies}: make it 0 or more for these params",
                        kind.name
                    ),
                ));
            }
            let copies = u64::try_from(copies).unwrap_or(u64::MAX);
            let start = inst.const_zone(&kind.start)?;
            let mut ids = Vec::new();
            for face in odometer(&domains) {
                let face_index = to_u32(
                    inst.faces.len() as u128,
                    ErrorCode::E2033,
                    kind.start.span,
                    "faces",
                )?;
                inst.faces.push(FaceInst {
                    kind: ki,
                    values: face,
                });
                let after = next_id.saturating_add(copies);
                if after > MAX_COMPONENTS {
                    return Err(fault(
                        ErrorCode::E2033,
                        kind.start.span,
                        format!("too many components: at most {MAX_COMPONENTS}"),
                    ));
                }
                while next_id < after {
                    ids.push(u32::try_from(next_id).unwrap_or(u32::MAX));
                    inst.comp_face.push(face_index);
                    next_id = next_id.saturating_add(1);
                }
            }
            inst.start.push((start, ids));
        }

        // Action domains (section 7.9).
        for a in &c.actions {
            let mut domains = Vec::new();
            let mut combos: u128 = 1;
            for p in &a.params {
                let d = inst.type_domain(&p.ty, a.span)?;
                combos = combos.saturating_mul(d.len());
                domains.push(d);
            }
            if combos > u128::from(MAX_ACTION_COMBINATIONS) {
                return Err(fault(
                    ErrorCode::E2028,
                    a.span,
                    format!(
                        "action `{}` has {combos} parameter combinations, at most {MAX_ACTION_COMBINATIONS} are allowed",
                        a.name
                    ),
                ));
            }
            inst.action_combos.push(odometer(&domains));
            inst.action_domains.push(domains);
        }

        // Trigger and condition instances (section 6.4).
        for (ti, t) in c.triggers.iter().enumerate() {
            let ti = to_u32(ti as u128, ErrorCode::E2033, t.span, "triggers")?;
            let keys = inst.keys(t.per);
            for key in keys {
                let zone_per = c.zones.get(t.zone as usize).and_then(|z| z.per);
                let watch_key = match &t.zone_key {
                    EmptiedKey::None => None,
                    EmptiedKey::PerKey => key,
                    EmptiedKey::Const(e) => Some(inst.const_value(e)?),
                };
                let Some(watch) = inst.zone_index(t.zone, zone_per, watch_key) else {
                    return Err(fault(
                        ErrorCode::E2038,
                        t.span,
                        format!(
                            "trigger `{}`: `emptied` needs a fixed instance of its zone",
                            t.name
                        ),
                    ));
                };
                inst.trigger_inst.push(TriggerInst {
                    trigger: ti,
                    key,
                    watch,
                });
            }
        }
        for (ci, k) in c.conditions.iter().enumerate() {
            let ci = to_u32(ci as u128, ErrorCode::E2033, Span::default(), "conditions")?;
            for key in inst.keys(k.per) {
                inst.condition_inst.push((ci, key));
            }
        }
        Ok(inst)
    }

    /// Keys of a `per` declaration in canonical order; `[None]` without `per`.
    fn keys(&self, per: Option<KeyTy>) -> Vec<Option<Value>> {
        match per {
            None => vec![None],
            Some(k) => {
                let d = self.key_domain(k);
                let mut out = Vec::new();
                let mut i: u128 = 0;
                while let Some(v) = d.nth(i) {
                    out.push(Some(v));
                    i = i.saturating_add(1);
                }
                out
            }
        }
    }

    /// The domain of a key type.
    pub(crate) fn key_domain(&self, k: KeyTy) -> Domain {
        match k {
            KeyTy::Player => Domain::Players(self.n),
            KeyTy::Sym(t) => {
                let n = self
                    .rules
                    .0
                    .sym_types
                    .get(t as usize)
                    .map_or(0, |s| u32::try_from(s.values.len()).unwrap_or(u32::MAX));
                Domain::Sym(t, n)
            }
            KeyTy::Cell(g) => {
                let (w, h) = self.grid_size.get(g as usize).copied().unwrap_or((0, 0));
                Domain::Cells { grid: g, w, h }
            }
        }
    }

    /// The domain of a parameter or field type; `int` bounds are evaluated
    /// and checked (`E2014`).
    pub(crate) fn type_domain(&self, ty: &TypeIr, span: Span) -> Run<Domain> {
        match ty {
            TypeIr::Bool => Ok(Domain::Bool),
            TypeIr::Key(k) => Ok(self.key_domain(*k)),
            TypeIr::Int { min, max } => {
                let lo = self.const_int(min)?;
                let hi = self.const_int(max)?;
                if lo > hi || !within_53(lo) || !within_53(hi) {
                    return Err(fault(
                        ErrorCode::E2014,
                        if min.span.is_unknown() {
                            span
                        } else {
                            min.span
                        },
                        format!(
                            "invalid range `{lo} to {hi}`: make it `A to B` with A ≤ B, within ±(2^53 − 1)"
                        ),
                    ));
                }
                Ok(Domain::Range(lo, hi))
            }
        }
    }

    /// The flat index of a zone instance.
    pub(crate) fn zone_index(
        &self,
        zone: u32,
        per: Option<KeyTy>,
        key: Option<Value>,
    ) -> Option<u32> {
        let base = *self.zone_base.get(zone as usize)?;
        let k = match (per, key) {
            (None, None) => 0,
            (Some(kt), Some(v)) => u32::try_from(self.key_domain(kt).index_of(v)?).ok()?,
            _ => return None,
        };
        base.checked_add(k)
    }

    /// The flat index of a counter instance.
    pub(crate) fn counter_index(&self, counter: u32, key: Option<Value>) -> Option<u32> {
        let base = *self.counter_base.get(counter as usize)?;
        let per = self.rules.0.counters.get(counter as usize)?.per;
        let k = match (per, key) {
            (None, None) => 0,
            (Some(kt), Some(v)) => u32::try_from(self.key_domain(kt).index_of(v)?).ok()?,
            _ => return None,
        };
        base.checked_add(k)
    }

    /// The key value of a zone instance, `None` without `per`.
    pub(crate) fn zone_key(&self, instance: u32) -> Option<Value> {
        let (zone, key) = *self.zone_inst.get(instance as usize)?;
        let per = self.rules.0.zones.get(zone as usize)?.per?;
        self.key_domain(per).nth(u128::from(key))
    }

    /// The key value of a counter instance, `None` without `per`.
    pub(crate) fn counter_key(&self, instance: u32) -> Option<Value> {
        let (counter, key) = *self.counter_inst.get(instance as usize)?;
        let per = self.rules.0.counters.get(counter as usize)?.per?;
        self.key_domain(per).nth(u128::from(key))
    }

    fn const_zone(&self, z: &crate::ir::ZoneRefIr) -> Run<u32> {
        let per = self.rules.0.zones.get(z.zone as usize).and_then(|x| x.per);
        let key = match &z.key {
            Some(k) => Some(self.const_value(k)?),
            None => None,
        };
        self.zone_index(z.zone, per, key).ok_or_else(|| {
            fault(
                ErrorCode::E2023,
                z.span,
                "invalid `start` zone: the key is not a value of the zone's `per` type",
            )
        })
    }

    pub(crate) fn const_int(&self, e: &Ex) -> Run<i64> {
        match self.const_value(e)? {
            Value::Int(v) => Ok(v),
            _ => Err(fault(ErrorCode::E2008, e.span, "`int` expected here")),
        }
    }

    /// Evaluates a constant expression (section 6.5) with the params and
    /// the player count of this instance.
    pub(crate) fn const_value(&self, e: &Ex) -> Run<Value> {
        let int = |x: &Ex| -> Run<i64> { self.const_int(x) };
        let boolean = |x: &Ex| -> Run<bool> {
            match self.const_value(x)? {
                Value::Bool(b) => Ok(b),
                _ => Err(fault(ErrorCode::E2008, x.span, "`bool` expected here")),
            }
        };
        match &e.kind {
            ExKind::Lit(v) => Ok(*v),
            ExKind::Param(i) => self
                .params
                .get(*i as usize)
                .copied()
                .ok_or_else(|| fault(ErrorCode::E2002, e.span, "unknown param")),
            ExKind::PlayerCount => Ok(Value::Int(i64::from(self.n))),
            ExKind::Neg(x) => Ok(Value::Int(checked_neg(int(x)?, e.span)?)),
            ExKind::Not(x) => Ok(Value::Bool(!boolean(x)?)),
            ExKind::Binary { op, left, right } => {
                let a = self.const_value(left)?;
                let b = self.const_value(right)?;
                binary(*op, a, b, e.span)
            }
            ExKind::And(a, b) => Ok(Value::Bool(boolean(a)? && boolean(b)?)),
            ExKind::Or(a, b) => Ok(Value::Bool(boolean(a)? || boolean(b)?)),
            ExKind::InRange { value, min, max } => {
                let v = int(value)?;
                Ok(Value::Bool(int(min)? <= v && v <= int(max)?))
            }
            ExKind::Min(a, b) => Ok(Value::Int(int(a)?.min(int(b)?))),
            ExKind::Max(a, b) => Ok(Value::Int(int(a)?.max(int(b)?))),
            _ => Err(fault(
                ErrorCode::E2013,
                e.span,
                "not a constant expression: use only literals, params, `count(players)` and arithmetic here",
            )),
        }
    }

    /// A value in the encoding of section 12.1.
    pub(crate) fn arg_value(&self, v: Value) -> ArgValue {
        match v {
            Value::Int(x) => ArgValue::Int(x),
            Value::Bool(b) => ArgValue::Bool(b),
            Value::Player(p) => ArgValue::Int(i64::from(p)),
            Value::Sym { ty, idx } => ArgValue::Name(
                self.rules
                    .0
                    .sym_types
                    .get(ty as usize)
                    .and_then(|t| t.values.get(idx as usize))
                    .cloned()
                    .unwrap_or_default(),
            ),
            Value::Cell { x, y, .. } => ArgValue::Cell { x, y },
            Value::Comp(id) => ArgValue::Int(i64::from(id)),
        }
    }

    /// The value of an argument for a parameter whose domain is `d`, or
    /// `None` when it is not one of its values (section 12.1).
    pub(crate) fn value_of_arg(&self, d: &Domain, a: &ArgValue) -> Option<Value> {
        let v = match (d, a) {
            (Domain::Bool, ArgValue::Bool(b)) => Value::Bool(*b),
            (Domain::Range(..), ArgValue::Int(x)) => Value::Int(*x),
            (Domain::Players(_), ArgValue::Int(x)) => Value::Player(u32::try_from(*x).ok()?),
            (Domain::Sym(ty, _), ArgValue::Name(name)) => {
                let t = self.rules.0.sym_types.get(*ty as usize)?;
                let idx = t.values.iter().position(|v| v == name)?;
                Value::Sym {
                    ty: *ty,
                    idx: u32::try_from(idx).ok()?,
                }
            }
            (Domain::Cells { grid, .. }, ArgValue::Cell { x, y }) => Value::Cell {
                grid: *grid,
                x: *x,
                y: *y,
            },
            _ => return None,
        };
        d.index_of(v).map(|_| v)
    }

    /// The face of a component id (section 10.7).
    pub(crate) fn face(&self, id: u32) -> Face {
        let c = &self.rules.0;
        let face = self
            .comp_face
            .get(id as usize)
            .and_then(|f| self.faces.get(*f as usize));
        let Some(face) = face else {
            return Face {
                kind: String::new(),
                fields: Vec::new(),
            };
        };
        let Some(kind) = c.kinds.get(face.kind as usize) else {
            return Face {
                kind: String::new(),
                fields: Vec::new(),
            };
        };
        Face {
            kind: kind.name.clone(),
            fields: kind
                .fields
                .iter()
                .zip(&face.values)
                .map(|(f, v)| (f.name.clone(), self.arg_value(*v)))
                .collect(),
        }
    }

    /// `true` when `ty` is an edge type.
    pub(crate) fn is_edge_type(&self, ty: u32) -> bool {
        self.rules
            .0
            .sym_types
            .get(ty as usize)
            .is_some_and(|t| t.kind == SymKind::Edge)
    }
}

fn param_value(v: ParamValue) -> Value {
    match v {
        ParamValue::Int(x) => Value::Int(x),
        ParamValue::Bool(b) => Value::Bool(b),
    }
}

/// Every combination of one value per domain, the first domain slowest
/// (section 6.4). One empty combination for no domains.
pub(crate) fn odometer(domains: &[Domain]) -> Vec<Vec<Value>> {
    let mut out = Vec::new();
    let mut index: Vec<u128> = vec![0; domains.len()];
    if domains.iter().any(|d| d.len() == 0) {
        return out;
    }
    loop {
        let combo: Option<Vec<Value>> =
            domains.iter().zip(&index).map(|(d, i)| d.nth(*i)).collect();
        match combo {
            Some(c) => out.push(c),
            None => return out,
        }
        // Advance the last position, carrying to the left.
        let mut pos = domains.len();
        loop {
            if pos == 0 {
                return out;
            }
            pos = pos.saturating_sub(1);
            let (Some(slot), Some(d)) = (index.get_mut(pos), domains.get(pos)) else {
                return out;
            };
            *slot = slot.saturating_add(1);
            if *slot < d.len() {
                break;
            }
            *slot = 0;
        }
    }
}
