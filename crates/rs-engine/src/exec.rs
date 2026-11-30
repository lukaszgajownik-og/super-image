//! The interpreter: expressions (section 8), statements (section 9),
//! triggers (section 10.5) and the step budget (section 10.8).
//!
//! A [`Machine`] runs one unit of execution: it owns the unit's set of fired
//! trigger instances and its step count. Expressions read the state
//! ([`Core`]) and never change it; statements change it. Every rule value
//! goes through checked arithmetic (section 8.2): overflow is `E3003`,
//! never wrapped or saturated.

use rs_dsl::Span;

use crate::error::{ErrorCode, Fault, Run, fault};
use crate::instance::{Domain, Instance};
use crate::ir::{
    AssignOp, BinOp, Ex, ExKind, Fold, SetEx, SetKind, SpecialAttr, St, StKind, Value, ZoneRefIr,
};
use crate::observer::{Event, Observer, Phase};
use crate::state::Core;

/// Steps one unit of execution may take (section 10.8).
pub const STEP_BUDGET: u64 = 1_000_000;

/// The bookkeeping of one unit of execution (section 10.5).
#[derive(Debug)]
pub(crate) struct Unit {
    steps: u64,
    fired: Vec<bool>,
    /// `false` in `final`, where triggers do not fire.
    pub(crate) triggers: bool,
}

impl Unit {
    pub(crate) fn new(inst: &Instance) -> Unit {
        Unit {
            steps: 0,
            fired: vec![false; inst.trigger_inst.len()],
            triggers: true,
        }
    }
}

/// Runs rules of one game instance within one unit of execution.
pub(crate) struct Machine<'a> {
    pub(crate) inst: &'a Instance,
    /// The performing player; `None` in setup, `final` and invariants.
    pub(crate) actor: Option<u32>,
    pub(crate) unit: Unit,
    pub(crate) obs: &'a mut dyn Observer,
    /// What the unit is for, reported with the events.
    pub(crate) phase: Phase,
}

// ---------------------------------------------------------------------------
// Checked integer arithmetic (section 8.2).
// ---------------------------------------------------------------------------

fn overflow(span: Span) -> Box<Fault> {
    fault(ErrorCode::E3003, span, "integer overflow")
}

pub(crate) fn checked_neg(a: i64, span: Span) -> Run<i64> {
    a.checked_neg().ok_or_else(|| overflow(span))
}

/// `a / b` rounded towards minus infinity.
pub(crate) fn floor_div(a: i64, b: i64, span: Span) -> Run<i64> {
    if b == 0 {
        return Err(fault(ErrorCode::E3004, span, "division by zero"));
    }
    let q = a.checked_div(b).ok_or_else(|| overflow(span))?;
    let r = a.checked_rem(b).ok_or_else(|| overflow(span))?;
    if r != 0 && (r < 0) != (b < 0) {
        q.checked_sub(1).ok_or_else(|| overflow(span))
    } else {
        Ok(q)
    }
}

/// `a mod b` with the sign of `b`; never overflows.
pub(crate) fn floor_mod(a: i64, b: i64, span: Span) -> Run<i64> {
    if b == 0 {
        return Err(fault(ErrorCode::E3004, span, "remainder by zero"));
    }
    if b == -1 {
        return Ok(0);
    }
    let r = a.checked_rem(b).ok_or_else(|| overflow(span))?;
    if r != 0 && (r < 0) != (b < 0) {
        r.checked_add(b).ok_or_else(|| overflow(span))
    } else {
        Ok(r)
    }
}

/// Whether two values have the same type, so that `==` may compare them
/// (section 8.3). Components never compare.
fn comparable(a: Value, b: Value) -> bool {
    match (a, b) {
        (Value::Int(_), Value::Int(_))
        | (Value::Bool(_), Value::Bool(_))
        | (Value::Player(_), Value::Player(_)) => true,
        (Value::Sym { ty: s, .. }, Value::Sym { ty: t, .. }) => s == t,
        (Value::Cell { grid: g, .. }, Value::Cell { grid: h, .. }) => g == h,
        _ => false,
    }
}

fn type_name(v: Value) -> &'static str {
    match v {
        Value::Int(_) => "int",
        Value::Bool(_) => "bool",
        Value::Player(_) => "player",
        Value::Sym { .. } => "an enum, node or edge value",
        Value::Cell { .. } => "cell",
        Value::Comp(_) => "component",
    }
}

fn mismatch(expected: &str, found: Value, span: Span) -> Box<Fault> {
    fault(
        ErrorCode::E2008,
        span,
        format!("{expected} expected here, found {}", type_name(found)),
    )
}

/// A binary operator other than `and` and `or`.
pub(crate) fn binary(op: BinOp, a: Value, b: Value, span: Span) -> Run<Value> {
    match op {
        BinOp::Eq | BinOp::Ne => {
            if !comparable(a, b) {
                return Err(fault(
                    ErrorCode::E2008,
                    span,
                    format!("cannot compare {} with {}", type_name(a), type_name(b)),
                ));
            }
            Ok(Value::Bool((a == b) == (op == BinOp::Eq)))
        }
        _ => {
            let (Value::Int(x), Value::Int(y)) = (a, b) else {
                let bad = if matches!(a, Value::Int(_)) { b } else { a };
                return Err(mismatch("`int`", bad, span));
            };
            let v = match op {
                BinOp::Lt => return Ok(Value::Bool(x < y)),
                BinOp::Le => return Ok(Value::Bool(x <= y)),
                BinOp::Gt => return Ok(Value::Bool(x > y)),
                BinOp::Ge => return Ok(Value::Bool(x >= y)),
                BinOp::Add => x.checked_add(y).ok_or_else(|| overflow(span))?,
                BinOp::Sub => x.checked_sub(y).ok_or_else(|| overflow(span))?,
                BinOp::Mul => x.checked_mul(y).ok_or_else(|| overflow(span))?,
                BinOp::Div => floor_div(x, y, span)?,
                BinOp::Mod => floor_mod(x, y, span)?,
                BinOp::Eq | BinOp::Ne => return Ok(Value::Bool(false)),
            };
            Ok(Value::Int(v))
        }
    }
}

fn slot_fault(span: Span) -> Box<Fault> {
    fault(ErrorCode::E2002, span, "unknown local name")
}

impl<'a> Machine<'a> {
    pub(crate) fn new(
        inst: &'a Instance,
        actor: Option<u32>,
        obs: &'a mut dyn Observer,
        phase: Phase,
    ) -> Self {
        Machine {
            inst,
            actor,
            unit: Unit::new(inst),
            obs,
            phase,
        }
    }

    /// Counts one step of the budget (section 10.8). The step that would
    /// exceed the budget is not started.
    pub(crate) fn step(&mut self, span: Span) -> Run<()> {
        self.unit.steps = self.unit.steps.saturating_add(1);
        if self.unit.steps > STEP_BUDGET {
            return Err(fault(
                ErrorCode::E3006,
                span,
                format!("step budget of {STEP_BUDGET} steps exceeded"),
            ));
        }
        Ok(())
    }

    // -- expressions --------------------------------------------------------

    pub(crate) fn int(&mut self, core: &Core, e: &Ex, frame: &mut [Value]) -> Run<i64> {
        match self.eval(core, e, frame)? {
            Value::Int(v) => Ok(v),
            other => Err(mismatch("`int`", other, e.span)),
        }
    }

    pub(crate) fn boolean(&mut self, core: &Core, e: &Ex, frame: &mut [Value]) -> Run<bool> {
        match self.eval(core, e, frame)? {
            Value::Bool(v) => Ok(v),
            other => Err(mismatch("`bool`", other, e.span)),
        }
    }

    pub(crate) fn player(&mut self, core: &Core, e: &Ex, frame: &mut [Value]) -> Run<u32> {
        match self.eval(core, e, frame)? {
            Value::Player(p) if p >= 1 && p <= self.inst.n => Ok(p),
            other => Err(mismatch("`player`", other, e.span)),
        }
    }

    /// The flat index of a zone instance.
    fn zone(&mut self, core: &Core, z: &ZoneRefIr, frame: &mut [Value]) -> Run<usize> {
        let key = match &z.key {
            Some(k) => Some(self.eval(core, k, frame)?),
            None => None,
        };
        let per = self
            .inst
            .rules
            .0
            .zones
            .get(z.zone as usize)
            .and_then(|x| x.per);
        self.inst
            .zone_index(z.zone, per, key)
            .map(|i| i as usize)
            .ok_or_else(|| {
                fault(
                    ErrorCode::E2008,
                    z.span,
                    "the key does not belong to the zone's `per` type",
                )
            })
    }

    fn zone_len(core: &Core, zone: usize) -> usize {
        core.zones.get(zone).map_or(0, |z| z.len())
    }

    pub(crate) fn eval(&mut self, core: &Core, e: &Ex, frame: &mut [Value]) -> Run<Value> {
        let span = e.span;
        match &e.kind {
            ExKind::Lit(v) => Ok(*v),
            ExKind::Local(slot) => frame
                .get(*slot as usize)
                .copied()
                .ok_or_else(|| slot_fault(span)),
            ExKind::Param(i) => self
                .inst
                .params
                .get(*i as usize)
                .copied()
                .ok_or_else(|| fault(ErrorCode::E2002, span, "unknown param")),
            ExKind::PlayerCount => Ok(Value::Int(i64::from(self.inst.n))),
            ExKind::Turns => Ok(Value::Int(core.turns)),
            ExKind::Actor => self.actor.map(Value::Player).ok_or_else(|| {
                fault(
                    ErrorCode::E3011,
                    span,
                    "`actor` is undefined: a trigger fired during setup",
                )
            }),
            ExKind::Counter { counter, key } => {
                let key = match key {
                    Some(k) => Some(self.eval(core, k, frame)?),
                    None => None,
                };
                let i = self.inst.counter_index(*counter, key).ok_or_else(|| {
                    fault(
                        ErrorCode::E2008,
                        span,
                        "the key does not belong to the counter's `per` type",
                    )
                })?;
                core.counters
                    .get(i as usize)
                    .map(|v| Value::Int(*v))
                    .ok_or_else(|| fault(ErrorCode::E2002, span, "unknown counter"))
            }
            ExKind::Count(z) => {
                let zone = self.zone(core, z, frame)?;
                let n = Self::zone_len(core, zone);
                Ok(Value::Int(i64::try_from(n).map_err(|_| overflow(span))?))
            }
            ExKind::CountSet(s) => {
                let d = self.set(core, s, frame)?;
                Ok(Value::Int(
                    i64::try_from(d.len()).map_err(|_| overflow(span))?,
                ))
            }
            ExKind::Top(z) => {
                let zone = self.zone(core, z, frame)?;
                core.zones
                    .get(zone)
                    .and_then(|q| q.front())
                    .map(|id| Value::Comp(*id))
                    .ok_or_else(|| fault(ErrorCode::E3005, span, "`top` of an empty zone"))
            }
            ExKind::Next(p) => {
                let p = self.player(core, p, frame)?;
                let next = p
                    .checked_rem(self.inst.n)
                    .and_then(|r| r.checked_add(1))
                    .ok_or_else(|| overflow(span))?;
                Ok(Value::Player(next))
            }
            ExKind::Seat(p) => Ok(Value::Int(i64::from(self.player(core, p, frame)?))),
            ExKind::Min(a, b) => {
                let a = self.int(core, a, frame)?;
                let b = self.int(core, b, frame)?;
                Ok(Value::Int(a.min(b)))
            }
            ExKind::Max(a, b) => {
                let a = self.int(core, a, frame)?;
                let b = self.int(core, b, frame)?;
                Ok(Value::Int(a.max(b)))
            }
            ExKind::Cell { grid, x, y } => {
                let x = self.int(core, x, frame)?;
                let y = self.int(core, y, frame)?;
                let (w, h) = self
                    .inst
                    .grid_size
                    .get(*grid as usize)
                    .copied()
                    .unwrap_or((0, 0));
                if !(1..=w).contains(&x) || !(1..=h).contains(&y) {
                    let name = self
                        .inst
                        .rules
                        .0
                        .grids
                        .get(*grid as usize)
                        .map_or("", |g| g.cell.as_str());
                    return Err(fault(
                        ErrorCode::E3013,
                        span,
                        format!("cell `{name}({x}, {y})` is outside the {w} × {h} grid"),
                    ));
                }
                Ok(Value::Cell { grid: *grid, x, y })
            }
            ExKind::Adjacent(a, b) => {
                let a = self.eval(core, a, frame)?;
                let b = self.eval(core, b, frame)?;
                self.adjacent(a, b, span).map(Value::Bool)
            }
            ExKind::Attr {
                object,
                name,
                special,
            } => {
                let v = self.eval(core, object, frame)?;
                self.attr(v, *name, *special, span)
            }
            ExKind::Neg(x) => {
                let v = self.int(core, x, frame)?;
                Ok(Value::Int(checked_neg(v, span)?))
            }
            ExKind::Not(x) => Ok(Value::Bool(!self.boolean(core, x, frame)?)),
            ExKind::Binary { op, left, right } => {
                let a = self.eval(core, left, frame)?;
                let b = self.eval(core, right, frame)?;
                binary(*op, a, b, span)
            }
            ExKind::And(a, b) => Ok(Value::Bool(
                self.boolean(core, a, frame)? && self.boolean(core, b, frame)?,
            )),
            ExKind::Or(a, b) => Ok(Value::Bool(
                self.boolean(core, a, frame)? || self.boolean(core, b, frame)?,
            )),
            ExKind::InRange { value, min, max } => {
                let v = self.int(core, value, frame)?;
                if self.int(core, min, frame)? > v {
                    return Ok(Value::Bool(false));
                }
                Ok(Value::Bool(v <= self.int(core, max, frame)?))
            }
            ExKind::Fold {
                fold,
                slot,
                over,
                body,
            } => {
                let set = self.set(core, over, frame)?;
                let mut total: i64 = 0;
                let mut i: u128 = 0;
                while let Some(v) = set.nth(i) {
                    self.step(span)?;
                    *frame
                        .get_mut(*slot as usize)
                        .ok_or_else(|| slot_fault(span))? = v;
                    match fold {
                        Fold::All => {
                            if !self.boolean(core, body, frame)? {
                                return Ok(Value::Bool(false));
                            }
                        }
                        Fold::Any => {
                            if self.boolean(core, body, frame)? {
                                return Ok(Value::Bool(true));
                            }
                        }
                        Fold::Sum => {
                            let x = self.int(core, body, frame)?;
                            total = total.checked_add(x).ok_or_else(|| overflow(span))?;
                        }
                    }
                    i = i.saturating_add(1);
                }
                Ok(match fold {
                    Fold::All => Value::Bool(true),
                    Fold::Any => Value::Bool(false),
                    Fold::Sum => Value::Int(total),
                })
            }
        }
    }

    /// The elements of a set, evaluated once (section 8.5).
    fn set(&mut self, core: &Core, s: &SetEx, frame: &mut [Value]) -> Run<Domain> {
        match &s.kind {
            SetKind::Players => Ok(Domain::Players(self.inst.n)),
            SetKind::Type(k) => Ok(self.inst.key_domain(*k)),
            SetKind::Range(a, b) => {
                let a = self.int(core, a, frame)?;
                let b = self.int(core, b, frame)?;
                Ok(Domain::Range(a, b))
            }
            SetKind::Neighbors(x) => {
                let x = self.eval(core, x, frame)?;
                self.neighbors(x, s.span).map(Domain::List)
            }
        }
    }

    /// `neighbors(x)` in canonical order (sections 6.4, 7.5).
    fn neighbors(&self, x: Value, span: Span) -> Run<Vec<Value>> {
        match x {
            Value::Sym { ty, idx } if !self.inst.is_edge_type(ty) => {
                let list = self
                    .inst
                    .rules
                    .0
                    .adjacency
                    .get(&(ty, idx))
                    .cloned()
                    .unwrap_or_default();
                if let Some((first, _)) = list.first()
                    && list.iter().any(|(t, _)| t != first)
                {
                    return Err(fault(
                        ErrorCode::E2008,
                        span,
                        "the neighbors of this node have different node types",
                    ));
                }
                Ok(list
                    .into_iter()
                    .map(|(ty, idx)| Value::Sym { ty, idx })
                    .collect())
            }
            Value::Cell { grid, x, y } => {
                let (w, h) = self
                    .inst
                    .grid_size
                    .get(grid as usize)
                    .copied()
                    .unwrap_or((0, 0));
                // Row-major order: the row above, the same row left to
                // right, the row below.
                let candidates = [
                    (Some(x), y.checked_sub(1)),
                    (x.checked_sub(1), Some(y)),
                    (x.checked_add(1), Some(y)),
                    (Some(x), y.checked_add(1)),
                ];
                Ok(candidates
                    .into_iter()
                    .filter_map(|(cx, cy)| {
                        let (cx, cy) = (cx?, cy?);
                        ((1..=w).contains(&cx) && (1..=h).contains(&cy)).then_some(Value::Cell {
                            grid,
                            x: cx,
                            y: cy,
                        })
                    })
                    .collect())
            }
            other => Err(mismatch("a node or a cell", other, span)),
        }
    }

    fn adjacent(&self, a: Value, b: Value, span: Span) -> Run<bool> {
        match (a, b) {
            (Value::Sym { ty, idx }, Value::Sym { ty: t2, idx: i2 })
                if !self.inst.is_edge_type(ty) && !self.inst.is_edge_type(t2) =>
            {
                Ok(self
                    .inst
                    .rules
                    .0
                    .adjacency
                    .get(&(ty, idx))
                    .is_some_and(|l| l.contains(&(t2, i2))))
            }
            (
                Value::Cell { grid, x, y },
                Value::Cell {
                    grid: g2,
                    x: x2,
                    y: y2,
                },
            ) if grid == g2 => {
                let dx = i128::from(x).abs_diff(i128::from(x2));
                let dy = i128::from(y).abs_diff(i128::from(y2));
                Ok(dx.checked_add(dy) == Some(1))
            }
            _ => Err(fault(
                ErrorCode::E2008,
                span,
                "`adjacent` takes two nodes of one graph or two cells of one grid",
            )),
        }
    }

    fn attr(&self, v: Value, name: u32, special: Option<SpecialAttr>, span: Span) -> Run<Value> {
        let rules = &self.inst.rules.0;
        let attr_name = || {
            rules
                .attr_names
                .get(name as usize)
                .map_or("", String::as_str)
        };
        match (v, special) {
            (Value::Comp(id), _) => {
                let face = self
                    .inst
                    .comp_face
                    .get(id as usize)
                    .and_then(|f| self.inst.faces.get(*f as usize));
                let found = face.and_then(|face| {
                    let kind = rules.kinds.get(face.kind as usize)?;
                    let pos = kind.fields.iter().position(|f| f.attr == name)?;
                    face.values.get(pos).copied()
                });
                found.ok_or_else(|| {
                    fault(
                        ErrorCode::E2010,
                        span,
                        format!("this component has no field `{}`", attr_name()),
                    )
                })
            }
            (Value::Sym { ty, idx }, Some(which @ (SpecialAttr::A | SpecialAttr::B)))
                if self.inst.is_edge_type(ty) =>
            {
                let ends = rules
                    .sym_types
                    .get(ty as usize)
                    .and_then(|t| t.ends.get(idx as usize))
                    .copied();
                let (a, b) = ends.ok_or_else(|| fault(ErrorCode::E2010, span, "unknown edge"))?;
                Ok(if which == SpecialAttr::A { a } else { b })
            }
            (Value::Cell { x, .. }, Some(SpecialAttr::X)) => Ok(Value::Int(x)),
            (Value::Cell { y, .. }, Some(SpecialAttr::Y)) => Ok(Value::Int(y)),
            (other, _) => Err(fault(
                ErrorCode::E2010,
                span,
                format!("{} has no field `{}`", type_name(other), attr_name()),
            )),
        }
    }

    // -- statements ---------------------------------------------------------
    //
    // Statements and trigger firings run on an explicit stack of tasks, not
    // on the Rust call stack: a chain of triggers is as long as the number
    // of trigger instances (section 10.5), which may be thousands, and
    // recursion would overflow the stack of a WASM or Windows thread (N-8).
    // Only expressions recurse, and their depth is bounded by the nesting
    // limit of the AST.

    /// Runs a block of statements with its triggers (section 10.5), as part
    /// of this unit. `frame` holds the locals of the block's owner (action
    /// parameters, `per` keys); locals bound inside are written there too.
    pub(crate) fn exec_block(
        &mut self,
        core: &mut Core,
        stmts: &'a [St],
        frame: &mut [Value],
    ) -> Run<()> {
        let mut run = Tasks {
            frames: vec![frame.to_vec()],
            tasks: vec![Task::Block {
                stmts,
                next: 0,
                frame: 0,
            }],
            triggers: 0,
        };
        let result = loop {
            match self.advance(core, &mut run) {
                Ok(true) => {}
                Ok(false) => break Ok(()),
                Err(mut f) => {
                    // An error inside a trigger, its guard included, is a
                    // trigger's: a cost check must not read it as "cannot
                    // be paid" (section 10.3).
                    if run.triggers > 0 {
                        f.in_trigger = true;
                    }
                    break Err(f);
                }
            }
        };
        if let Some(root) = run.frames.first() {
            for (slot, v) in frame.iter_mut().zip(root) {
                *slot = *v;
            }
        }
        result
    }

    /// Runs the next task; `false` when there is none left.
    fn advance(&mut self, core: &mut Core, run: &mut Tasks<'a>) -> Run<bool> {
        let next = match run.tasks.last_mut() {
            None => return Ok(false),
            Some(Task::Block { stmts, next, frame }) => match stmts.get(*next) {
                Some(st) => {
                    *next = next.saturating_add(1);
                    Next::Stmt(st, *frame)
                }
                None => Next::Pop,
            },
            Some(Task::For {
                set,
                i,
                slot,
                body,
                span,
                frame,
            }) => match set.nth(*i) {
                Some(v) => {
                    *i = i.saturating_add(1);
                    Next::Iteration {
                        value: v,
                        slot: *slot,
                        body,
                        span: *span,
                        frame: *frame,
                    }
                }
                None => Next::Pop,
            },
            Some(Task::Fire { hits, next }) => match hits.get(*next) {
                Some(t) => {
                    *next = next.saturating_add(1);
                    Next::Fire(*t)
                }
                None => Next::Pop,
            },
            Some(Task::EndTrigger) => Next::EndTrigger,
        };
        match next {
            Next::Pop => {
                run.tasks.pop();
            }
            Next::EndTrigger => {
                run.tasks.pop();
                run.frames.pop();
                run.triggers = run.triggers.saturating_sub(1);
            }
            Next::Iteration {
                value,
                slot,
                body,
                span,
                frame,
            } => {
                self.step(span)?;
                *run.frames
                    .get_mut(frame)
                    .and_then(|f| f.get_mut(slot as usize))
                    .ok_or_else(|| slot_fault(span))? = value;
                run.tasks.push(Task::Block {
                    stmts: body,
                    next: 0,
                    frame,
                });
            }
            Next::Stmt(st, frame) => self.statement(core, run, st, frame)?,
            Next::Fire(t) => self.fire(core, run, t)?,
        }
        Ok(true)
    }

    fn statement(&mut self, core: &mut Core, run: &mut Tasks<'a>, st: &'a St, f: usize) -> Run<()> {
        let frame = run.frames.get_mut(f).ok_or_else(|| slot_fault(st.span))?;
        match &st.kind {
            StKind::If {
                branches,
                otherwise,
            } => {
                let mut body = otherwise.as_deref();
                for (cond, b) in branches {
                    if self.boolean(core, cond, frame)? {
                        body = Some(b);
                        break;
                    }
                }
                if let Some(stmts) = body {
                    run.tasks.push(Task::Block {
                        stmts,
                        next: 0,
                        frame: f,
                    });
                }
            }
            StKind::For { slot, over, body } => {
                let set = self.set(core, over, frame)?;
                run.tasks.push(Task::For {
                    set,
                    i: 0,
                    slot: *slot,
                    body,
                    span: st.span,
                    frame: f,
                });
            }
            _ => {
                let before = self.watch(core);
                self.primitive(core, st, frame)?;
                if let Some(before) = before {
                    let hits = self.emptied(core, &before);
                    if !hits.is_empty() {
                        run.tasks.push(Task::Fire { hits, next: 0 });
                    }
                }
            }
        }
        Ok(())
    }

    /// Which watched zone instances hold components before a primitive
    /// statement; `None` when no `emptied` trigger can fire.
    fn watch(&self, core: &Core) -> Option<Vec<bool>> {
        if !self.unit.triggers || self.inst.trigger_inst.is_empty() {
            return None;
        }
        Some(
            self.inst
                .trigger_inst
                .iter()
                .map(|t| Self::zone_len(core, t.watch as usize) > 0)
                .collect(),
        )
    }

    /// One primitive statement (section 9), without its triggers.
    fn primitive(&mut self, core: &mut Core, st: &St, frame: &mut [Value]) -> Run<()> {
        self.step(st.span)?;
        if self.obs.active() {
            self.obs.on_event(&Event::Statement {
                phase: self.phase,
                span: st.span,
            });
        }
        match &st.kind {
            StKind::Move {
                amount,
                from,
                to,
                bottom,
            } => self.do_move(core, amount.as_ref(), from, to, *bottom, frame, st.span)?,
            StKind::Deal { amount, from, to } => {
                self.do_deal(core, amount.as_ref(), from, *to, frame, st.span)?;
            }
            StKind::Shuffle(z) => {
                let zone = self.zone(core, z, frame)?;
                if let Some(q) = core.zones.get_mut(zone) {
                    core.rng.shuffle(q.make_contiguous());
                }
            }
            StKind::Let { slot, value } => {
                let v = self.eval(core, value, frame)?;
                *frame
                    .get_mut(*slot as usize)
                    .ok_or_else(|| slot_fault(st.span))? = v;
            }
            StKind::Roll { slot, min, max } => {
                let a = self.int(core, min, frame)?;
                let b = self.int(core, max, frame)?;
                let v = core.rng.roll(a, b).ok_or_else(|| {
                    fault(
                        ErrorCode::E3009,
                        st.span,
                        format!("`roll {a} to {b}` has an empty or too large range"),
                    )
                })?;
                *frame
                    .get_mut(*slot as usize)
                    .ok_or_else(|| slot_fault(st.span))? = Value::Int(v);
            }
            StKind::Assign {
                counter,
                key,
                op,
                value,
            } => self.do_assign(core, *counter, key.as_ref(), *op, value, frame, st.span)?,
            // Compound statements never reach here: `statement` runs them.
            StKind::If { .. } | StKind::For { .. } => {}
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per part of the statement"
    )]
    fn do_move(
        &mut self,
        core: &mut Core,
        amount: Option<&Ex>,
        from: &ZoneRefIr,
        to: &ZoneRefIr,
        bottom: bool,
        frame: &mut [Value],
        span: Span,
    ) -> Run<()> {
        let n = match amount {
            Some(e) => Some(self.int(core, e, frame)?),
            None => None,
        };
        let src = self.zone(core, from, frame)?;
        let dst = self.zone(core, to, frame)?;
        let have = Self::zone_len(core, src);
        let n = match n {
            None => have,
            Some(n) if n < 0 => {
                return Err(fault(
                    ErrorCode::E3010,
                    span,
                    format!("negative amount {n} in `move`"),
                ));
            }
            Some(n) => {
                let n = usize::try_from(n).unwrap_or(usize::MAX);
                if n > have {
                    return Err(fault(
                        ErrorCode::E3001,
                        span,
                        format!("not enough components to move: {n} wanted, {have} in the zone"),
                    ));
                }
                n
            }
        };
        for _ in 0..n {
            self.single_move(core, src, dst, bottom, span)?;
        }
        Ok(())
    }

    /// One component from the top (or lowest id) of `src` into `dst`
    /// (section 9.1).
    fn single_move(
        &self,
        core: &mut Core,
        src: usize,
        dst: usize,
        bottom: bool,
        span: Span,
    ) -> Run<()> {
        let c = core
            .zones
            .get_mut(src)
            .and_then(|q| q.pop_front())
            .ok_or_else(|| fault(ErrorCode::E3001, span, "not enough components to move"))?;
        let ordered = self
            .inst
            .zone_inst
            .get(dst)
            .and_then(|(z, _)| self.inst.rules.0.zones.get(*z as usize))
            .is_some_and(|z| z.ordered);
        let q = core
            .zones
            .get_mut(dst)
            .ok_or_else(|| fault(ErrorCode::E2003, span, "unknown zone instance"))?;
        if ordered {
            if bottom {
                q.push_back(c);
            } else {
                q.push_front(c);
            }
        } else {
            let pos = q.binary_search(&c).unwrap_or_else(|p| p);
            q.insert(pos, c);
        }
        Ok(())
    }

    fn do_deal(
        &mut self,
        core: &mut Core,
        amount: Option<&Ex>,
        from: &ZoneRefIr,
        to: u32,
        frame: &mut [Value],
        span: Span,
    ) -> Run<()> {
        let n = match amount {
            Some(e) => Some(self.int(core, e, frame)?),
            None => None,
        };
        if let Some(n) = n
            && n < 0
        {
            return Err(fault(
                ErrorCode::E3010,
                span,
                format!("negative amount {n} in `deal`"),
            ));
        }
        let src = self.zone(core, from, frame)?;
        let seats = self.inst.n;
        let target = |p: u32| -> Run<usize> {
            self.inst
                .zone_index(to, Some(crate::ir::KeyTy::Player), Some(Value::Player(p)))
                .map(|i| i as usize)
                .ok_or_else(|| {
                    fault(
                        ErrorCode::E2022,
                        span,
                        "`deal` target is not a `per player` zone",
                    )
                })
        };
        let have = Self::zone_len(core, src);
        match n {
            Some(n) => {
                let need = u64::try_from(n)
                    .ok()
                    .and_then(|n| n.checked_mul(u64::from(seats)));
                if need.is_none_or(|need| need > have as u64) {
                    return Err(fault(
                        ErrorCode::E3001,
                        span,
                        format!(
                            "not enough components to deal {n} to each of {seats} players: {have} in the zone"
                        ),
                    ));
                }
                for _ in 0..n {
                    for p in 1..=seats {
                        let dst = target(p)?;
                        self.single_move(core, src, dst, false, span)?;
                    }
                }
            }
            None => {
                let mut p: u32 = 1;
                for _ in 0..have {
                    let dst = target(p)?;
                    self.single_move(core, src, dst, false, span)?;
                    p = if p >= seats { 1 } else { p.saturating_add(1) };
                }
            }
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per part of the statement"
    )]
    fn do_assign(
        &mut self,
        core: &mut Core,
        counter: u32,
        key: Option<&Ex>,
        op: AssignOp,
        value: &Ex,
        frame: &mut [Value],
        span: Span,
    ) -> Run<()> {
        let key = match key {
            Some(k) => Some(self.eval(core, k, frame)?),
            None => None,
        };
        let i = self.inst.counter_index(counter, key).ok_or_else(|| {
            fault(
                ErrorCode::E2008,
                span,
                "the key does not belong to the counter's `per` type",
            )
        })? as usize;
        let v = self.int(core, value, frame)?;
        let old = core
            .counters
            .get(i)
            .copied()
            .ok_or_else(|| fault(ErrorCode::E2002, span, "unknown counter"))?;
        let new = match op {
            AssignOp::Set => v,
            AssignOp::Add => old.checked_add(v).ok_or_else(|| overflow(span))?,
            AssignOp::Sub => old.checked_sub(v).ok_or_else(|| overflow(span))?,
        };
        let (min, max, _) = self
            .inst
            .counter_range
            .get(counter as usize)
            .copied()
            .unwrap_or((0, 0, 0));
        if new < min || new > max {
            let name = self
                .inst
                .rules
                .0
                .counters
                .get(counter as usize)
                .map_or("", |c| c.name.as_str());
            return Err(fault(
                ErrorCode::E3002,
                span,
                format!("counter `{name}` would be {new}, outside `{min} to {max}`"),
            ));
        }
        if let Some(slot) = core.counters.get_mut(i) {
            *slot = new;
        }
        Ok(())
    }

    // -- triggers (section 10.5) --------------------------------------------

    /// The trigger instances, in instance order, whose zone held components
    /// before the statement and holds none now.
    fn emptied(&self, core: &Core, before: &[bool]) -> Vec<usize> {
        self.inst
            .trigger_inst
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                before.get(*i).copied().unwrap_or(false)
                    && Self::zone_len(core, t.watch as usize) == 0
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Fires one trigger instance, unless it already fired in this unit or
    /// its guard is false: its effect is pushed as a block with its own
    /// frame and runs before the statement after the one that emptied the
    /// zone (depth-first).
    fn fire(&mut self, core: &mut Core, run: &mut Tasks<'a>, i: usize) -> Run<()> {
        if self.unit.fired.get(i).copied().unwrap_or(true) {
            return Ok(());
        }
        let inst = self.inst;
        let Some(ti) = inst.trigger_inst.get(i) else {
            return Ok(());
        };
        let Some(t) = inst.rules.0.triggers.get(ti.trigger as usize) else {
            return Ok(());
        };
        let mut frame = vec![Value::Int(0); t.slots as usize];
        if let (Some(k), Some(slot)) = (ti.key, frame.first_mut()) {
            *slot = k;
        }
        // From here on an error belongs to the trigger.
        run.triggers = run.triggers.saturating_add(1);
        if let Some(when) = &t.when
            && !self.boolean(core, when, &mut frame)?
        {
            run.triggers = run.triggers.saturating_sub(1);
            return Ok(());
        }
        if let Some(f) = self.unit.fired.get_mut(i) {
            *f = true;
        }
        self.step(t.span)?;
        if self.obs.active() {
            let key = ti.key.map(|k| inst.arg_value(k));
            self.obs.on_event(&Event::Trigger {
                phase: self.phase,
                trigger: &t.name,
                key,
                span: t.span,
            });
        }
        let index = run.frames.len();
        run.frames.push(frame);
        run.tasks.push(Task::EndTrigger);
        run.tasks.push(Task::Block {
            stmts: &t.effect,
            next: 0,
            frame: index,
        });
        Ok(())
    }
}

/// The explicit stack of one [`Machine::exec_block`].
struct Tasks<'a> {
    /// Local frames: the block's owner first, then one per running trigger.
    frames: Vec<Vec<Value>>,
    tasks: Vec<Task<'a>>,
    /// Running triggers, their guards included.
    triggers: usize,
}

enum Task<'a> {
    /// The statements of a block, from `next` on, with locals in `frame`.
    Block {
        stmts: &'a [St],
        next: usize,
        frame: usize,
    },
    /// The remaining iterations of a `for`.
    For {
        set: Domain,
        i: u128,
        slot: u32,
        body: &'a [St],
        span: Span,
        frame: usize,
    },
    /// Trigger instances whose event happened, to fire in order.
    Fire { hits: Vec<usize>, next: usize },
    /// The end of a trigger's effect: drop its frame.
    EndTrigger,
}

/// What [`Machine::advance`] does next.
enum Next<'a> {
    Pop,
    EndTrigger,
    Stmt(&'a St, usize),
    Iteration {
        value: Value,
        slot: u32,
        body: &'a [St],
        span: Span,
        frame: usize,
    },
    Fire(usize),
}

#[cfg(test)]
mod tests {
    use rs_dsl::Span;

    use super::{floor_div, floor_mod};
    use crate::error::ErrorCode;

    // US-106 D-4 (section 8.2): floor division and modulo, and their errors.
    #[test]
    fn integer_division_follows_section_8_2() {
        let s = Span::default();
        assert_eq!(floor_div(7, 2, s).unwrap(), 3);
        assert_eq!(floor_div(-7, 2, s).unwrap(), -4);
        assert_eq!(floor_div(7, -2, s).unwrap(), -4);
        assert_eq!(floor_div(-7, -2, s).unwrap(), 3);
        assert_eq!(floor_mod(7, 3, s).unwrap(), 1);
        assert_eq!(floor_mod(-7, 3, s).unwrap(), 2);
        assert_eq!(floor_mod(7, -3, s).unwrap(), -2);
        assert_eq!(floor_mod(i64::MIN, -1, s).unwrap(), 0);
        assert_eq!(floor_div(1, 0, s).unwrap_err().code, ErrorCode::E3004);
        assert_eq!(floor_mod(1, 0, s).unwrap_err().code, ErrorCode::E3004);
        assert_eq!(
            floor_div(i64::MIN, -1, s).unwrap_err().code,
            ErrorCode::E3003
        );
        for a in -20..=20 {
            for b in [-7, -3, -2, -1, 1, 2, 3, 7] {
                let q = floor_div(a, b, s).unwrap();
                let r = floor_mod(a, b, s).unwrap();
                assert_eq!(a, b * q + r, "{a} {b}");
                assert!(r == 0 || (r < 0) == (b < 0), "{a} mod {b} = {r}");
            }
        }
    }
}
