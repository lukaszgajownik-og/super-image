//! Constant expressions (section 6.5 of the spec).
//!
//! `copies`, counter ranges and defaults, ranges in types, grid sizes and
//! the keys of `start` and `emptied` are evaluated once per game instance,
//! after the params and the player count are known (section 10.2). The
//! validator (US-104) evaluates them with the default params for every
//! allowed player count, to report `E2014`, `E2028`, `E2032`, `E2033` and
//! `E2034` before a game runs; the engine (US-106) evaluates them with the
//! params of the game it creates. Both use this module, so they agree.
//!
//! Arithmetic is the checked integer arithmetic of section 8.2: overflow is
//! `E3003`, division by zero `E3004`, never wrapped or saturated.

use std::collections::BTreeMap;

use crate::ast::{BinaryOp, Board, Component, Expr, Program, Type, UnaryOp};
use crate::span::Span;

/// Largest bound of a range, of a default and of a literal: 2^53 - 1
/// (sections 3.8 and 7.2).
pub const MAX_BOUND: i64 = 9_007_199_254_740_991;

/// The value of a constant expression.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConstValue {
    /// An integer.
    Int(i64),
    /// `true` or `false`.
    Bool(bool),
    /// An enum, node or edge value: its type and its name.
    Named {
        /// The enum, node type or edge type.
        ty: String,
        /// The value.
        name: String,
    },
}

impl ConstValue {
    /// The integer, if this is one.
    pub const fn as_int(&self) -> Option<i64> {
        match self {
            ConstValue::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            ConstValue::Bool(v) => Some(*v),
            _ => None,
        }
    }
}

impl core::fmt::Display for ConstValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ConstValue::Int(v) => write!(f, "{v}"),
            ConstValue::Bool(v) => write!(f, "{v}"),
            ConstValue::Named { name, .. } => f.write_str(name),
        }
    }
}

/// Why a constant expression has no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConstError {
    /// The expression (at `span`) is not constant: `E2013`.
    NotConstant(Span),
    /// A value of the wrong type for the operation at `span`. The validator
    /// reports these as `E2008` before it evaluates anything.
    Type(Span),
    /// Integer overflow at `span`: rule error `E3003`.
    Overflow(Span),
    /// Division or remainder by zero at `span`: rule error `E3004`.
    DivisionByZero(Span),
}

impl ConstError {
    /// The diagnostic or rule error code of this failure.
    pub const fn code(&self) -> &'static str {
        match self {
            ConstError::NotConstant(_) => "E2013",
            ConstError::Type(_) => "E2008",
            ConstError::Overflow(_) => "E3003",
            ConstError::DivisionByZero(_) => "E3004",
        }
    }

    /// Where it failed.
    pub const fn span(&self) -> Span {
        match self {
            ConstError::NotConstant(s)
            | ConstError::Type(s)
            | ConstError::Overflow(s)
            | ConstError::DivisionByZero(s) => *s,
        }
    }
}

/// `a / b` rounded towards minus infinity (section 8.2); `None` for
/// `b == 0` and for the one overflowing case.
pub fn floor_div(a: i64, b: i64) -> Option<i64> {
    let q = a.checked_div(b)?;
    let r = a.checked_rem(b)?;
    if r != 0 && ((r < 0) != (b < 0)) {
        q.checked_sub(1)
    } else {
        Some(q)
    }
}

/// `a mod b` with the sign of `b` (section 8.2); `None` for `b == 0`.
pub fn floor_mod(a: i64, b: i64) -> Option<i64> {
    if b == 0 {
        return None;
    }
    if b == -1 {
        return Some(0);
    }
    let r = a.checked_rem(b)?;
    if r != 0 && ((r < 0) != (b < 0)) {
        r.checked_add(b)
    } else {
        Some(r)
    }
}

/// The names a constant expression may use, with their values: params,
/// enum, node and edge values, the player count, and the fields of the card
/// face whose `copies` is evaluated.
#[derive(Clone, Debug)]
pub struct ConstEnv {
    names: BTreeMap<String, ConstValue>,
    player_count: i64,
}

impl ConstEnv {
    /// The constants of `program` with every param at its default and
    /// `player_count` players. A param whose default is not a literal of
    /// its type is left out (the validator reports it).
    pub fn new(program: &Program, player_count: u64) -> ConstEnv {
        let mut env = ConstEnv {
            names: BTreeMap::new(),
            player_count: i64::try_from(player_count).unwrap_or(i64::MAX),
        };
        for component in &program.components {
            if let Component::Enum(e) = component {
                for value in &e.values {
                    env.insert_value(&e.name, value);
                }
            }
        }
        for board in &program.board {
            if let Board::Graph(g) = board {
                for node in &g.nodes {
                    for value in &node.values {
                        env.insert_value(&node.name, value);
                    }
                }
                for edge_type in &g.edges {
                    for edge in &edge_type.edges {
                        env.insert_value(&edge_type.name, &edge.name);
                    }
                }
            }
        }
        let literal = ConstEnv {
            names: BTreeMap::new(),
            player_count: env.player_count,
        };
        for param in &program.params {
            if let Ok(value) = literal.eval(&param.default) {
                let fits = matches!(
                    (&param.ty, &value),
                    (Type::IntType { .. }, ConstValue::Int(_))
                        | (Type::BoolType { .. }, ConstValue::Bool(_))
                );
                if fits {
                    env.names.insert(param.name.clone(), value);
                }
            }
        }
        env
    }

    fn insert_value(&mut self, ty: &str, name: &str) {
        self.names
            .entry(name.to_owned())
            .or_insert_with(|| ConstValue::Named {
                ty: ty.to_owned(),
                name: name.to_owned(),
            });
    }

    /// The player count.
    pub const fn player_count(&self) -> i64 {
        self.player_count
    }

    /// The value of a param, an enum, node or edge value, or a bound field.
    pub fn get(&self, name: &str) -> Option<&ConstValue> {
        self.names.get(name)
    }

    /// Overrides a param (US-105) or binds a card field for `copies`
    /// (section 6.5: inside `copies` a field name refers to the field, even
    /// when a global has the same name).
    pub fn bind(&mut self, name: &str, value: ConstValue) {
        self.names.insert(name.to_owned(), value);
    }

    /// Evaluates a constant expression.
    pub fn eval(&self, expr: &Expr) -> Result<ConstValue, ConstError> {
        let span = expr.span();
        match expr {
            Expr::Int { value, .. } => Ok(ConstValue::Int(*value)),
            Expr::Bool { value, .. } => Ok(ConstValue::Bool(*value)),
            Expr::Paren { expr, .. } => self.eval(expr),
            Expr::Name { name, .. } => self
                .names
                .get(name)
                .cloned()
                .ok_or(ConstError::NotConstant(span)),
            Expr::Call { callee, args, .. } => self.call(callee, args, span),
            Expr::Unary { op, operand, .. } => {
                let v = self.eval(operand)?;
                match (op, v) {
                    (UnaryOp::Neg, ConstValue::Int(i)) => i
                        .checked_neg()
                        .map(ConstValue::Int)
                        .ok_or(ConstError::Overflow(span)),
                    (UnaryOp::Not, ConstValue::Bool(b)) => Ok(ConstValue::Bool(!b)),
                    _ => Err(ConstError::Type(span)),
                }
            }
            Expr::Binary {
                op, left, right, ..
            } => self.binary(*op, left, right, span),
            Expr::InRange {
                value, min, max, ..
            } => {
                let v = self.int(value)?;
                let lo = self.int(min)?;
                let hi = self.int(max)?;
                Ok(ConstValue::Bool(lo <= v && v <= hi))
            }
            Expr::Comprehension { .. } | Expr::Attr { .. } | Expr::Range { .. } => {
                Err(ConstError::NotConstant(span))
            }
        }
    }

    /// Evaluates a constant expression that must be an `int`.
    pub fn int(&self, expr: &Expr) -> Result<i64, ConstError> {
        match self.eval(expr)? {
            ConstValue::Int(v) => Ok(v),
            _ => Err(ConstError::Type(expr.span())),
        }
    }

    fn call(&self, callee: &str, args: &[Expr], span: Span) -> Result<ConstValue, ConstError> {
        match (callee, args) {
            ("count", [Expr::Name { name, .. }]) if name == "players" => {
                Ok(ConstValue::Int(self.player_count))
            }
            ("min", [a, b]) => Ok(ConstValue::Int(self.int(a)?.min(self.int(b)?))),
            ("max", [a, b]) => Ok(ConstValue::Int(self.int(a)?.max(self.int(b)?))),
            _ => Err(ConstError::NotConstant(span)),
        }
    }

    fn binary(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Result<ConstValue, ConstError> {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let l = self.eval(left)?.as_bool().ok_or(ConstError::Type(span))?;
                // Short circuit (section 8.1).
                if (op == BinaryOp::And && !l) || (op == BinaryOp::Or && l) {
                    return Ok(ConstValue::Bool(l));
                }
                let r = self.eval(right)?.as_bool().ok_or(ConstError::Type(span))?;
                Ok(ConstValue::Bool(r))
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                let l = self.eval(left)?;
                let r = self.eval(right)?;
                let same_type = match (&l, &r) {
                    (ConstValue::Int(_), ConstValue::Int(_))
                    | (ConstValue::Bool(_), ConstValue::Bool(_)) => true,
                    (ConstValue::Named { ty: a, .. }, ConstValue::Named { ty: b, .. }) => a == b,
                    _ => false,
                };
                if !same_type {
                    return Err(ConstError::Type(span));
                }
                Ok(ConstValue::Bool((l == r) == (op == BinaryOp::Eq)))
            }
            _ => {
                let l = self.int(left)?;
                let r = self.int(right)?;
                let overflow = ConstError::Overflow(span);
                let value = match op {
                    BinaryOp::Lt => return Ok(ConstValue::Bool(l < r)),
                    BinaryOp::Le => return Ok(ConstValue::Bool(l <= r)),
                    BinaryOp::Gt => return Ok(ConstValue::Bool(l > r)),
                    BinaryOp::Ge => return Ok(ConstValue::Bool(l >= r)),
                    BinaryOp::Add => l.checked_add(r).ok_or(overflow)?,
                    BinaryOp::Sub => l.checked_sub(r).ok_or(overflow)?,
                    BinaryOp::Mul => l.checked_mul(r).ok_or(overflow)?,
                    BinaryOp::Div => {
                        if r == 0 {
                            return Err(ConstError::DivisionByZero(span));
                        }
                        floor_div(l, r).ok_or(overflow)?
                    }
                    BinaryOp::Mod => floor_mod(l, r).ok_or(ConstError::DivisionByZero(span))?,
                    _ => return Err(ConstError::Type(span)),
                };
                Ok(ConstValue::Int(value))
            }
        }
    }
}

/// `true` when the expression reads a param or the player count, so its
/// value may change with the params and players of a game.
pub fn depends_on_params(program: &Program, expr: &Expr) -> bool {
    match expr {
        Expr::Int { .. } | Expr::Bool { .. } => false,
        Expr::Name { name, .. } => program.params.iter().any(|p| &p.name == name),
        Expr::Call { callee, args, .. } => {
            (callee == "count"
                && matches!(args.as_slice(), [Expr::Name { name, .. }] if name == "players"))
                || args.iter().any(|a| depends_on_params(program, a))
        }
        Expr::Paren { expr, .. } => depends_on_params(program, expr),
        Expr::Unary { operand, .. } => depends_on_params(program, operand),
        Expr::Binary { left, right, .. } => {
            depends_on_params(program, left) || depends_on_params(program, right)
        }
        Expr::InRange {
            value, min, max, ..
        } => {
            depends_on_params(program, value)
                || depends_on_params(program, min)
                || depends_on_params(program, max)
        }
        Expr::Comprehension { .. } | Expr::Attr { .. } | Expr::Range { .. } => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(src: &str) -> Program {
        crate::parse(src).unwrap_or_else(|e| panic!("{e}"))
    }

    // US-104 D-4: floor division and modulo of section 8.2.
    #[test]
    fn us104_floor_div_and_mod() {
        assert_eq!(floor_div(7, 2), Some(3));
        assert_eq!(floor_div(-7, 2), Some(-4));
        assert_eq!(floor_div(7, -2), Some(-4));
        assert_eq!(floor_div(1, 0), None);
        assert_eq!(floor_div(i64::MIN, -1), None);
        assert_eq!(floor_mod(7, 3), Some(1));
        assert_eq!(floor_mod(-7, 3), Some(2));
        assert_eq!(floor_mod(7, -3), Some(-2));
        assert_eq!(floor_mod(i64::MIN, -1), Some(0));
        assert_eq!(floor_mod(1, 0), None);
    }

    // US-104 US-106: constants of Nim with the default params.
    #[test]
    fn us104_evaluates_nim_constants() {
        // The constants of games/nim/nim.rsm (unit tests of a core crate
        // read nothing outside the crate).
        let src = "dsl 0\n\nparams {\n  param left_size: int 1 to 20 = 3\n  \
                   param middle_size: int 1 to 20 = 4\n  param right_size: int 1 to 20 = 5\n}\n\n\
                   components {\n  enum heap_name { left, middle, right }\n  token stone {\n    \
                   copies: left_size + middle_size + right_size\n    start: supply\n  }\n}\n";
        let p = program(src);
        let env = ConstEnv::new(&p, 2);
        let Some(Component::Token(stone)) = p.components.get(1) else {
            panic!("stone")
        };
        let copies = stone.copies.as_ref().map(|c| env.eval(c));
        assert_eq!(copies, Some(Ok(ConstValue::Int(12))));
        assert_eq!(
            env.get("left"),
            Some(&ConstValue::Named {
                ty: "heap_name".into(),
                name: "left".into()
            })
        );
    }

    // US-104 D-4: overflow and division by zero are errors, not wrapping.
    #[test]
    fn us104_checked_arithmetic() {
        let p = program(
            "dsl 0\n\nparams {\n  param a: int 0 to 10 = 0\n}\n\ninvariants {\n  invariant i: 1 / a == 9_007_199_254_740_991 * 9_007_199_254_740_991\n}\n",
        );
        let env = ConstEnv::new(&p, 3);
        let Some(inv) = p.invariants.first() else {
            panic!("invariant")
        };
        let Expr::Binary { left, right, .. } = &inv.expr else {
            panic!("binary")
        };
        assert!(matches!(env.eval(left), Err(ConstError::DivisionByZero(_))));
        assert!(matches!(env.eval(right), Err(ConstError::Overflow(_))));
        assert_eq!(ConstError::Overflow(Span::default()).code(), "E3003");
        let count = Expr::Call {
            callee: "count".into(),
            args: vec![Expr::Name {
                name: "players".into(),
                span: Span::default().into(),
            }],
            span: Span::default().into(),
        };
        assert_eq!(env.eval(&count), Ok(ConstValue::Int(3)));
        assert!(depends_on_params(&p, left));
        assert!(depends_on_params(&p, &count));
    }
}
