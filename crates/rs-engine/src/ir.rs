//! The resolved form of the rules that the interpreter runs.
//!
//! [`crate::Rules::compile`] turns the syntactic AST of rs-dsl into this
//! form once: names become indices (params, counters, zones, actions,
//! locals as frame slots), so running a game never looks a name up. The IR
//! does not depend on params or the player count; [`crate::instance`]
//! evaluates the constant expressions for one game instance.
//!
//! The constructs of US-207 (section 13.4) add variants here and in
//! [`crate::exec`]: the match statements there are exhaustive, so the
//! compiler lists every place a new construct needs.

use rs_dsl::Span;

/// A runtime value (section 6.3). Zones and sets are not values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Value {
    /// `int`.
    Int(i64),
    /// `bool`.
    Bool(bool),
    /// A seat, 1 to n.
    Player(u32),
    /// A value of an enum, node or edge type: the type and the index of
    /// the value in declaration order.
    Sym { ty: u32, idx: u32 },
    /// A grid cell, 1 ≤ x ≤ width, 1 ≤ y ≤ height.
    Cell { grid: u32, x: i64, y: i64 },
    /// A component, by id (section 7.4). Never shown to players.
    Comp(u32),
}

/// A finite type that can key zones, counters, conditions and triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyTy {
    /// `player`.
    Player,
    /// An enum, node or edge type.
    Sym(u32),
    /// The cell type of a grid.
    Cell(u32),
}

/// A finite type of a parameter or field (section 6.3).
#[derive(Clone, Debug)]
pub(crate) enum TypeIr {
    /// `bool`.
    Bool,
    /// `int A to B`, bounds constant.
    Int { min: Ex, max: Ex },
    /// `player`, an enum, node, edge or cell type.
    Key(KeyTy),
}

/// A reference to a zone instance: the zone and, for `per`, the key.
#[derive(Clone, Debug)]
pub(crate) struct ZoneRefIr {
    pub(crate) zone: u32,
    pub(crate) key: Option<Box<Ex>>,
    pub(crate) span: Span,
}

/// An expression with its place in the DSL.
#[derive(Clone, Debug)]
pub(crate) struct Ex {
    pub(crate) kind: ExKind,
    pub(crate) span: Span,
}

/// Comparison and arithmetic operators (`and`, `or` short-circuit and have
/// their own variants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

/// `all`, `any`, `sum` over a set (section 8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fold {
    All,
    Any,
    Sum,
}

/// A field access `x.f` that does not name a card field (section 8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpecialAttr {
    /// `e.a` of an edge, or a card field called `a`.
    A,
    /// `e.b` of an edge, or a card field called `b`.
    B,
    /// `c.x` of a cell, or a card field called `x`.
    X,
    /// `c.y` of a cell, or a card field called `y`.
    Y,
}

#[derive(Clone, Debug)]
pub(crate) enum ExKind {
    Lit(Value),
    Local(u32),
    Param(u32),
    /// `count(players)`.
    PlayerCount,
    Turns,
    Actor,
    Counter {
        counter: u32,
        key: Option<Box<Ex>>,
    },
    /// `count(z)`.
    Count(ZoneRefIr),
    /// `count(s)` of a set.
    CountSet(Box<SetEx>),
    Top(ZoneRefIr),
    Next(Box<Ex>),
    Seat(Box<Ex>),
    Min(Box<Ex>, Box<Ex>),
    Max(Box<Ex>, Box<Ex>),
    /// `square(x, y)`.
    Cell {
        grid: u32,
        x: Box<Ex>,
        y: Box<Ex>,
    },
    Adjacent(Box<Ex>, Box<Ex>),
    /// `x.f`: `name` indexes the attribute names of the rules.
    Attr {
        object: Box<Ex>,
        name: u32,
        special: Option<SpecialAttr>,
    },
    Neg(Box<Ex>),
    Not(Box<Ex>),
    Binary {
        op: BinOp,
        left: Box<Ex>,
        right: Box<Ex>,
    },
    And(Box<Ex>, Box<Ex>),
    Or(Box<Ex>, Box<Ex>),
    InRange {
        value: Box<Ex>,
        min: Box<Ex>,
        max: Box<Ex>,
    },
    Fold {
        fold: Fold,
        slot: u32,
        over: Box<SetEx>,
        body: Box<Ex>,
    },
}

/// A set for `for`, comprehensions and `count(s)` (section 8.5).
#[derive(Clone, Debug)]
pub(crate) struct SetEx {
    pub(crate) kind: SetKind,
    pub(crate) span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum SetKind {
    Players,
    /// An enum, node, edge or cell type.
    Type(KeyTy),
    Range(Box<Ex>, Box<Ex>),
    Neighbors(Box<Ex>),
}

/// A statement with its place in the DSL.
#[derive(Clone, Debug)]
pub(crate) struct St {
    pub(crate) kind: StKind,
    pub(crate) span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssignOp {
    Set,
    Add,
    Sub,
}

#[derive(Clone, Debug)]
pub(crate) enum StKind {
    /// `move N from A to B`; `amount` is `None` for `all`.
    Move {
        amount: Option<Ex>,
        from: ZoneRefIr,
        to: ZoneRefIr,
        bottom: bool,
    },
    /// `deal N from A to z`; `to` is a `per player` zone.
    Deal {
        amount: Option<Ex>,
        from: ZoneRefIr,
        to: u32,
    },
    Shuffle(ZoneRefIr),
    Let {
        slot: u32,
        value: Ex,
    },
    Roll {
        slot: u32,
        min: Ex,
        max: Ex,
    },
    Assign {
        counter: u32,
        key: Option<Ex>,
        op: AssignOp,
        value: Ex,
    },
    If {
        branches: Vec<(Ex, Vec<St>)>,
        otherwise: Option<Vec<St>>,
    },
    For {
        slot: u32,
        over: SetEx,
        body: Vec<St>,
    },
}
