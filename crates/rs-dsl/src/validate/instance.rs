//! Checks of a game instance (section 10.2, step 2): constant expressions
//! evaluated with the default params, once for every allowed player count,
//! so that the designer learns about `E2014`, `E2028`, `E2032`, `E2033`
//! and `E2034` from `check`, not from `sim` (US-104 brief, section 5).
//! Also `W2103`, a `require` condition that is always false.

use std::collections::BTreeSet;

use crate::ast::{Board, Component, Expr, Type};
use crate::consteval::{ConstEnv, ConstError, ConstValue, MAX_BOUND, depends_on_params};
use crate::diagnostic::{Code, Diagnostic};
use crate::span::Span;

use super::symbols::Sym;
use super::{Validator, grouped};

/// Most parameter combinations of one action (section 7.9).
const MAX_COMBINATIONS: i128 = 65_536;
/// Most components of one game instance (section 7.4).
const MAX_COMPONENTS: i128 = 1_048_576;

/// What was already reported, so each declaration gets one diagnostic
/// even when several player counts fail.
#[derive(Default)]
struct Reported {
    spans: BTreeSet<(u32, u32, u32, u32, &'static str)>,
}

impl Reported {
    fn first(&mut self, span: Span, what: &'static str) -> bool {
        self.spans
            .insert((span.line, span.column, span.end_line, span.end_column, what))
    }
}

impl Validator<'_> {
    pub(super) fn check_instances(&mut self) {
        let Some(players) = &self.p.players else {
            return;
        };
        if !(1 <= players.min && players.min <= players.max && players.max <= 64) {
            return;
        }
        let mut reported = Reported::default();
        let counts: Vec<u64> = (players.min..=players.max).collect();
        for &n in &counts {
            let env = ConstEnv::new(self.p, n);
            self.counter_ranges(&env, n, &mut reported);
            self.grid_sizes(&env, n, &mut reported);
            self.field_ranges(&env, n, &mut reported);
            self.action_domains(&env, n, &mut reported);
            self.components(&env, n, &mut reported);
        }
        self.always_false(&counts);
    }

    fn note(&self, e: &Expr, n: u64) -> Option<String> {
        depends_on_params(self.p, e).then(|| with_defaults(n))
    }

    /// Evaluates an `int` constant; errors other than a value are reported
    /// elsewhere (`E2013`, `E2008`) or by the engine (`E3003`, `E3004`).
    fn int_value(env: &ConstEnv, e: &Expr) -> Option<i64> {
        env.int(e).ok()
    }

    fn bound_ok(&mut self, e: &Expr, v: i64, n: u64, reported: &mut Reported) -> bool {
        if v.unsigned_abs() <= MAX_BOUND.unsigned_abs() {
            return true;
        }
        if reported.first(e.span(), "bound") {
            let mut d = Diagnostic::new(
                Code::E2014,
                e.span(),
                format!(
                    "bound `{}` is beyond 9_007_199_254_740_991",
                    grouped(i128::from(v))
                ),
            )
            .label("too large to be exact in JSON")
            .help("make the range `A to B` with A <= B and put the default inside it");
            if let Some(note) = self.note(e, n) {
                d = d.note(note);
            }
            self.push(d);
        }
        false
    }

    fn empty_range(
        &mut self,
        span: Span,
        lo: i64,
        hi: i64,
        note: Option<String>,
        reported: &mut Reported,
    ) {
        if reported.first(span, "range") {
            let mut d = Diagnostic::new(Code::E2014, span, format!("empty range `{lo} to {hi}`"))
                .label("the first bound is above the second")
                .help("make the range `A to B` with A <= B and put the default inside it");
            if let Some(note) = note {
                d = d.note(note);
            }
            self.push(d);
        }
    }

    fn counter_ranges(&mut self, env: &ConstEnv, n: u64, reported: &mut Reported) {
        let p = self.p;
        for component in &p.components {
            let Component::Counter(c) = component else {
                continue;
            };
            let (Some(lo), Some(hi), Some(d)) = (
                Validator::int_value(env, &c.min),
                Validator::int_value(env, &c.max),
                Validator::int_value(env, &c.default),
            ) else {
                continue;
            };
            if !(self.bound_ok(&c.min, lo, n, reported) & self.bound_ok(&c.max, hi, n, reported)) {
                continue;
            }
            let span = c.min.span().to(c.max.span());
            let depends = depends_on_params(p, &c.min) || depends_on_params(p, &c.max);
            if lo > hi {
                self.empty_range(span, lo, hi, depends.then(|| with_defaults(n)), reported);
                continue;
            }
            if (d < lo || d > hi) && reported.first(c.default.span(), "default") {
                let mut diag = Diagnostic::new(
                    Code::E2014,
                    c.default.span(),
                    format!("default `{d}` is outside `{lo} to {hi}`"),
                )
                .label("outside the range")
                .help("make the range `A to B` with A <= B and put the default inside it");
                if depends || depends_on_params(p, &c.default) {
                    diag = diag.note(with_defaults(n));
                }
                self.push(diag);
            }
        }
    }

    fn grid_sizes(&mut self, env: &ConstEnv, n: u64, reported: &mut Reported) {
        let p = self.p;
        for board in &p.board {
            let Board::Grid(g) = board else { continue };
            for (key, e) in [("width", &g.width), ("height", &g.height)] {
                let Some(v) = Validator::int_value(env, e) else {
                    continue;
                };
                if v < 1 && reported.first(e.span(), "grid") {
                    let mut d = Diagnostic::new(Code::E2032, e.span(), "invalid grid size")
                        .label(format!("`{key}` is {v}"))
                        .help("use `width` and `height` of at least 1");
                    if let Some(note) = self.note(e, n) {
                        d = d.note(note);
                    }
                    self.push(d);
                }
            }
        }
    }

    /// Ranges of card fields and action parameters are not empty.
    fn field_ranges(&mut self, env: &ConstEnv, n: u64, reported: &mut Reported) {
        let p = self.p;
        let mut types: Vec<&Type> = Vec::new();
        for component in &p.components {
            if let Component::Card(c) = component {
                types.extend(c.fields.iter().map(|f| &f.ty));
            }
        }
        for action in &p.actions {
            types.extend(action.params.iter().map(|f| &f.ty));
        }
        for ty in types {
            let Type::IntType { min, max, span } = ty else {
                continue;
            };
            let (Some(lo), Some(hi)) = (
                Validator::int_value(env, min),
                Validator::int_value(env, max),
            ) else {
                continue;
            };
            if !(self.bound_ok(min, lo, n, reported) & self.bound_ok(max, hi, n, reported)) {
                continue;
            }
            if lo > hi {
                let depends = depends_on_params(p, min) || depends_on_params(p, max);
                self.empty_range(
                    span.get(),
                    lo,
                    hi,
                    depends.then(|| with_defaults(n)),
                    reported,
                );
            }
        }
    }

    /// The number of values of a finite type, `None` when unknown.
    fn domain_size(&self, ty: &Type, env: &ConstEnv, n: u64) -> Option<i128> {
        match ty {
            Type::BoolType { .. } => Some(2),
            Type::IntType { min, max, .. } => {
                let lo = i128::from(env.int(min).ok()?);
                let hi = i128::from(env.int(max).ok()?);
                Some(if hi < lo {
                    0
                } else {
                    hi.checked_sub(lo)?.checked_add(1)?
                })
            }
            Type::NamedType { name, .. } => {
                if name == "player" {
                    return Some(i128::from(n));
                }
                let sym = &self.syms.get(name)?.sym;
                let count = |f: &dyn Fn(&Sym) -> bool| {
                    i128::try_from(self.syms.values().filter(|d| f(&d.sym)).count()).ok()
                };
                match sym {
                    Sym::Enum => count(&|s| matches!(s, Sym::EnumValue(e) if e == name)),
                    Sym::NodeType(_) => count(&|s| matches!(s, Sym::NodeValue(t) if t == name)),
                    Sym::EdgeType(_) => count(&|s| matches!(s, Sym::EdgeValue(t) if t == name)),
                    Sym::CellType(_) => {
                        let grid = self.p.board.iter().find_map(|b| match b {
                            Board::Grid(g) if &g.cell == name => Some(g),
                            _ => None,
                        })?;
                        let w = i128::from(env.int(&grid.width).ok()?.max(0));
                        let h = i128::from(env.int(&grid.height).ok()?.max(0));
                        w.checked_mul(h)
                    }
                    _ => None,
                }
            }
        }
    }

    fn action_domains(&mut self, env: &ConstEnv, n: u64, reported: &mut Reported) {
        let p = self.p;
        for action in &p.actions {
            let mut total: i128 = 1;
            let mut known = true;
            for field in &action.params {
                match self.domain_size(&field.ty, env, n) {
                    Some(size) => total = total.saturating_mul(size),
                    None => known = false,
                }
            }
            if !known || total <= MAX_COMBINATIONS {
                continue;
            }
            let span = self.loc.name_or(action.span.get(), &action.name);
            if reported.first(span, "combinations") {
                self.push(
                    Diagnostic::new(
                        Code::E2028,
                        span,
                        format!(
                            "action `{}` has {} parameter combinations, at most 65_536",
                            action.name,
                            grouped(total)
                        ),
                    )
                    .label("too many candidate actions")
                    .note(with_defaults(n))
                    .help("narrow the parameter ranges (at most 65_536 combinations), or split the action"),
                );
            }
        }
    }

    /// The values of a finite type, for evaluating `copies` per face.
    fn domain_values(&self, ty: &Type, env: &ConstEnv) -> Option<Vec<ConstValue>> {
        match ty {
            Type::BoolType { .. } => Some(vec![ConstValue::Bool(false), ConstValue::Bool(true)]),
            Type::IntType { min, max, .. } => {
                let lo = env.int(min).ok()?;
                let hi = env.int(max).ok()?;
                let size = i128::from(hi).checked_sub(i128::from(lo))?;
                if size > MAX_COMPONENTS {
                    return None;
                }
                Some((lo..=hi).map(ConstValue::Int).collect())
            }
            Type::NamedType { name, .. } => {
                // Values in declaration order (section 6.4).
                let mut values: Option<Vec<String>> = None;
                for component in &self.p.components {
                    if let Component::Enum(e) = component
                        && &e.name == name
                    {
                        values = Some(e.values.clone());
                    }
                }
                for board in &self.p.board {
                    let Board::Graph(g) = board else { continue };
                    for node in g.nodes.iter().filter(|t| &t.name == name) {
                        values = Some(node.values.clone());
                    }
                    for edge_type in g.edges.iter().filter(|t| &t.name == name) {
                        values = Some(edge_type.edges.iter().map(|e| e.name.clone()).collect());
                    }
                }
                Some(
                    values?
                        .into_iter()
                        .map(|v| ConstValue::Named {
                            ty: name.clone(),
                            name: v,
                        })
                        .collect(),
                )
            }
        }
    }

    /// `E2034` and `E2033`.
    fn components(&mut self, env: &ConstEnv, n: u64, reported: &mut Reported) {
        let p = self.p;
        let mut total: i128 = 0;
        let mut crossed: Option<Span> = None;
        for component in &p.components {
            let (name, decl, copies, fields) = match component {
                Component::Token(t) => (&t.name, t.span.get(), t.copies.as_ref(), Vec::new()),
                Component::Card(c) => (
                    &c.name,
                    c.span.get(),
                    c.copies.as_ref(),
                    c.fields
                        .iter()
                        .map(|f| (f.name.clone(), &f.ty))
                        .collect::<Vec<_>>(),
                ),
                _ => continue,
            };
            let Some(count) = self.kind_count(name, copies, &fields, env, n, reported) else {
                continue;
            };
            total = total.saturating_add(count);
            if total > MAX_COMPONENTS && crossed.is_none() {
                crossed = Some(self.loc.name_or(decl, name));
            }
        }
        if let Some(span) = crossed
            && reported.first(span, "components")
        {
            self.push(
                Diagnostic::new(
                    Code::E2033,
                    span,
                    format!("{} components, at most 1_048_576", grouped(total)),
                )
                .label("the limit is passed here")
                .note(with_defaults(n))
                .help("use at most 1_048_576 components"),
            );
        }
    }

    /// The number of components of one kind; reports negative `copies`.
    fn kind_count(
        &mut self,
        name: &str,
        copies: Option<&Expr>,
        fields: &[(String, &Type)],
        env: &ConstEnv,
        n: u64,
        reported: &mut Reported,
    ) -> Option<i128> {
        let mut faces: i128 = 1;
        for (_, ty) in fields {
            faces = faces.saturating_mul(self.domain_size(ty, env, n)?);
        }
        let Some(copies) = copies else {
            return Some(faces);
        };
        let uses_fields = fields.iter().any(|(f, _)| mentions(copies, f));
        if !uses_fields {
            let c = env.int(copies).ok()?;
            if c < 0 {
                self.negative(name, copies, c, n, reported);
                return None;
            }
            return Some(faces.saturating_mul(i128::from(c)));
        }
        // `copies` depends on the face: evaluate it for each face, in the
        // canonical order (first field slowest).
        if faces > MAX_COMPONENTS {
            return Some(faces);
        }
        let mut domains: Vec<(String, Vec<ConstValue>)> = Vec::new();
        for (f, ty) in fields {
            domains.push((f.clone(), self.domain_values(ty, env)?));
        }
        let mut total: i128 = 0;
        let mut index = vec![0usize; domains.len()];
        // One copy of the constants for the kind; each face rebinds its fields.
        let mut face_env = env.clone();
        loop {
            for ((f, values), i) in domains.iter().zip(&index) {
                face_env.bind(f, values.get(*i)?.clone());
            }
            match face_env.int(copies) {
                Ok(c) if c < 0 => {
                    self.negative(name, copies, c, n, reported);
                    return None;
                }
                Ok(c) => total = total.saturating_add(i128::from(c)),
                Err(ConstError::Overflow(_) | ConstError::DivisionByZero(_)) | Err(_) => {
                    return None;
                }
            }
            // Next face: the last field varies fastest.
            let mut carry = true;
            for (slot, (_, values)) in index.iter_mut().zip(&domains).rev() {
                if !carry {
                    break;
                }
                *slot = slot.saturating_add(1);
                if *slot >= values.len() {
                    *slot = 0;
                } else {
                    carry = false;
                }
            }
            if carry {
                break;
            }
        }
        Some(total)
    }

    fn negative(&mut self, name: &str, copies: &Expr, c: i64, n: u64, reported: &mut Reported) {
        if !reported.first(copies.span(), "copies") {
            return;
        }
        let mut d = Diagnostic::new(
            Code::E2034,
            copies.span(),
            format!("negative `copies` for `{name}`: {}", grouped(i128::from(c))),
        )
        .label("fewer than no components")
        .help("make `copies` 0 or more for these params");
        if let Some(note) = self.note(copies, n) {
            d = d.note(note);
        }
        self.push(d);
    }

    /// `W2103`: a constant `require` condition that is `false` for every
    /// player count with the default params.
    fn always_false(&mut self, counts: &[u64]) {
        let p = self.p;
        for action in &p.actions {
            for r in &action.require {
                if !self.is_constant(&r.expr) {
                    continue;
                }
                let never = counts
                    .iter()
                    .all(|&n| ConstEnv::new(p, n).eval(&r.expr) == Ok(ConstValue::Bool(false)));
                if never && !counts.is_empty() {
                    self.push(
                        Diagnostic::new(
                            Code::W2103,
                            r.expr.span(),
                            format!(
                                "condition is always false, action `{}` can never be legal",
                                action.name
                            ),
                        )
                        .label("false with the default params")
                        .help("check the condition and the param defaults"),
                    );
                }
            }
        }
    }
}

fn with_defaults(n: u64) -> String {
    if n == 1 {
        "with default params and 1 player".to_owned()
    } else {
        format!("with default params and {n} players")
    }
}

/// `true` when `name` occurs as a name in the expression.
fn mentions(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Name { name: n, .. } => n == name,
        Expr::Int { .. } | Expr::Bool { .. } => false,
        Expr::Call { args, .. } => args.iter().any(|a| mentions(a, name)),
        Expr::Paren { expr, .. } => mentions(expr, name),
        Expr::Unary { operand, .. } => mentions(operand, name),
        Expr::Binary { left, right, .. } => mentions(left, name) || mentions(right, name),
        Expr::InRange {
            value, min, max, ..
        } => mentions(value, name) || mentions(min, name) || mentions(max, name),
        Expr::Comprehension { body, over, .. } => mentions(body, name) || mentions(over, name),
        Expr::Attr { object, .. } => mentions(object, name),
        Expr::Range { min, max, .. } => mentions(min, name) || mentions(max, name),
    }
}

#[cfg(test)]
mod tests {
    use super::super::symbols::Ty;

    // US-104: the error type fits everywhere, so one mistake gives one
    // diagnostic.
    #[test]
    fn us104_error_type_fits() {
        assert!(Ty::Error.fits(&Ty::Int));
        assert!(Ty::Bool.fits(&Ty::Error));
        assert!(!Ty::Bool.fits(&Ty::Int));
    }
}
