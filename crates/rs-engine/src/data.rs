//! Actions, observations and outcomes as data (section 12 of the spec).
//!
//! These are the shapes shared by the engine, the reference implementation
//! (US-202), replays (US-108) and bots (US-311). They hold names, never
//! internal ids, so a value means the same in every implementation.
//! Serialised with serde they are the JSON of section 12; object keys come
//! in the order of the spec, and readers do not depend on key order.

use core::fmt;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A value of an action argument, of a zone or counter key, or of a card
/// field, in the encoding of section 12.1.
///
/// - `int` is [`ArgValue::Int`];
/// - `bool` is [`ArgValue::Bool`];
/// - enum, node and edge values are [`ArgValue::Name`];
/// - a `player` is [`ArgValue::Int`] with the seat number (JSON has no
///   separate player type; the type of the parameter or key decides);
/// - a cell is [`ArgValue::Cell`], `{"x": 3, "y": 1}` in JSON.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    /// An `int`, or a player as its seat number.
    Int(i64),
    /// A `bool`.
    Bool(bool),
    /// An enum, node or edge value, by name.
    Name(String),
    /// A grid cell.
    Cell {
        /// Column, from 1.
        x: i64,
        /// Row, from 1.
        y: i64,
    },
}

impl fmt::Display for ArgValue {
    /// The canonical text form of section 12.1: `2`, `true`, `left`,
    /// and `(3, 1)` for a cell.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgValue::Int(v) => write!(f, "{v}"),
            ArgValue::Bool(v) => write!(f, "{v}"),
            ArgValue::Name(v) => f.write_str(v),
            ArgValue::Cell { x, y } => write!(f, "({x}, {y})"),
        }
    }
}

/// The value of a param (section 7.2): `int` or `bool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    /// An `int` param.
    Int(i64),
    /// A `bool` param.
    Bool(bool),
}

impl fmt::Display for ParamValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParamValue::Int(v) => write!(f, "{v}"),
            ParamValue::Bool(v) => write!(f, "{v}"),
        }
    }
}

/// An action (section 12.1):
/// `{"player": 1, "action": "take", "args": {"which": "left", "amount": 2}}`.
///
/// `args` has one entry per parameter. The engine lists them in declaration
/// order, which is the order of the JSON and text forms; [`crate::apply`]
/// matches them by name. Two actions are equal when player, name and the
/// arguments are equal, whatever the order of `args` (section 12.1):
/// `==`, `Hash` and `Ord` compare the arguments sorted by name.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    /// The seat performing the action.
    pub player: u32,
    /// The action name.
    pub action: String,
    /// The arguments, by parameter name.
    #[serde(with = "ordered_map")]
    pub args: Vec<(String, ArgValue)>,
}

impl Action {
    /// An action without arguments, for example `flip`.
    pub fn new(player: u32, action: &str) -> Self {
        Self {
            player,
            action: action.to_owned(),
            args: Vec::new(),
        }
    }

    /// Adds an argument; for building actions by hand.
    #[must_use]
    pub fn arg(mut self, name: &str, value: ArgValue) -> Self {
        self.args.push((name.to_owned(), value));
        self
    }

    /// Equality of section 12.1, the same as `==`: the order of `args`
    /// does not matter.
    pub fn same_as(&self, other: &Action) -> bool {
        self == other
    }

    /// The key that `==`, `Hash` and `Ord` compare.
    fn key(&self) -> (u32, &str, Vec<(&str, &ArgValue)>) {
        let mut args: Vec<(&str, &ArgValue)> =
            self.args.iter().map(|(n, v)| (n.as_str(), v)).collect();
        args.sort();
        (self.player, self.action.as_str(), args)
    }

    /// The canonical text form with the seat in front, as in a log line:
    /// `seat 1: take(which: left, amount: 2)`.
    pub fn log_line(&self) -> String {
        format!("seat {}: {self}", self.player)
    }
}

impl PartialEq for Action {
    fn eq(&self, other: &Action) -> bool {
        self.player == other.player
            && self.action == other.action
            && self.args.len() == other.args.len()
            && self.key() == other.key()
    }
}

impl Eq for Action {}

impl core::hash::Hash for Action {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl PartialOrd for Action {
    fn partial_cmp(&self, other: &Action) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Action {
    fn cmp(&self, other: &Action) -> core::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl fmt::Display for Action {
    /// The canonical text form of section 12.1: the name, then the
    /// arguments in the order of `args`: `take(which: left, amount: 2)`,
    /// `flip`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.action)?;
        if self.args.is_empty() {
            return Ok(());
        }
        f.write_str("(")?;
        for (i, (name, value)) in self.args.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{name}: {value}")?;
        }
        f.write_str(")")
    }
}

/// The face of a component (section 10.7): its kind and field values, never
/// its id. `{"kind": "playing_card", "fields": {"rank": 14, "suit": "clubs"}}`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Face {
    /// The token or card kind.
    pub kind: String,
    /// Field values in declaration order; empty for a token.
    #[serde(with = "ordered_map")]
    pub fields: Vec<(String, ArgValue)>,
}

/// One zone instance in an observation (section 12.2).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ZoneView {
    /// The zone name.
    pub zone: String,
    /// The key in the encoding of section 12.1, `None` without `per`.
    pub key: Option<ArgValue>,
    /// Number of components; every zone shows it.
    pub count: u64,
    /// The faces, from the top for an ordered zone, in face order for an
    /// unordered one; `None` when the observer may not see them.
    pub components: Option<Vec<Face>>,
}

/// One counter instance (sections 12.2 and 10.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CounterView {
    /// The counter name.
    pub counter: String,
    /// The key, `None` without `per`.
    pub key: Option<ArgValue>,
    /// The current value.
    pub value: i64,
}

/// How a game ended (sections 10.6 and 12.3):
/// `{"condition": "out_of_cards", "key": 1, "ranks": [2, 1]}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Outcome {
    /// The end condition that ended the game.
    pub condition: String,
    /// Its key for a `per` condition, else `None`.
    pub key: Option<ArgValue>,
    /// `ranks[i]` is the rank of seat `i + 1`; rank 1 is best.
    pub ranks: Vec<u32>,
}

/// What one player sees (sections 10.7 and 12.2).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Observation {
    /// The observing seat.
    pub player: u32,
    /// Number of players.
    pub player_count: u32,
    /// The seat whose turn it is.
    pub current_player: u32,
    /// The name of the current step.
    pub step: String,
    /// Completed turns.
    pub turns: i64,
    /// Every param with its value, in declaration order.
    #[serde(with = "ordered_map")]
    pub params: Vec<(String, ParamValue)>,
    /// Every zone instance in instance order (section 6.4).
    pub zones: Vec<ZoneView>,
    /// Every counter instance in instance order; all counters are public.
    pub counters: Vec<CounterView>,
    /// The outcome once the game is over.
    pub outcome: Option<Outcome>,
}

/// One zone instance of a [`StateSnapshot`]: the component ids it holds,
/// in storage order (section 7.6).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ZoneSnapshot {
    /// The zone name.
    pub zone: String,
    /// The key, `None` without `per`.
    pub key: Option<ArgValue>,
    /// Component ids; position 0 is the top of an ordered zone.
    pub ids: Vec<u32>,
}

/// Every part of the logical state of section 10.1 except the rules, in a
/// fixed order: zones and counters in instance order. US-107 hashes it and
/// US-108 serialises it; it shows ids and the generator, so it is not an
/// observation and must never reach a bot.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StateSnapshot {
    /// Number of players.
    pub player_count: u32,
    /// Every param with its value, in declaration order.
    #[serde(with = "ordered_map")]
    pub params: Vec<(String, ParamValue)>,
    /// Every zone instance in instance order.
    pub zones: Vec<ZoneSnapshot>,
    /// Every counter instance in instance order.
    pub counters: Vec<CounterView>,
    /// The seat whose turn it is.
    pub current_player: u32,
    /// The name of the current step.
    pub step: String,
    /// Completed turns.
    pub turns: i64,
    /// The four words of the rules generator (section 11.1).
    pub rng: [u64; 4],
    /// The outcome once the game is over.
    pub outcome: Option<Outcome>,
}

/// Serialises a list of `(name, value)` pairs as a JSON object with its keys
/// in list order, and reads one back in document order. A repeated key is an
/// error.
pub mod ordered_map {
    use super::{
        Deserialize, Deserializer, MapAccess, Serialize, SerializeMap, Serializer, Visitor, fmt,
    };

    /// Writes the pairs as an object.
    pub fn serialize<S, V>(pairs: &[(String, V)], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
        V: Serialize,
    {
        let mut map = serializer.serialize_map(Some(pairs.len()))?;
        for (k, v) in pairs {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }

    /// Reads an object into pairs, in document order.
    pub fn deserialize<'de, D, V>(deserializer: D) -> Result<Vec<(String, V)>, D::Error>
    where
        D: Deserializer<'de>,
        V: Deserialize<'de>,
    {
        struct PairsVisitor<V>(core::marker::PhantomData<V>);

        impl<'de, V: Deserialize<'de>> Visitor<'de> for PairsVisitor<V> {
            type Value = Vec<(String, V)>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut out: Vec<(String, V)> = Vec::new();
                while let Some((k, v)) = access.next_entry::<String, V>()? {
                    if out.iter().any(|(seen, _)| *seen == k) {
                        return Err(serde::de::Error::custom(format!("duplicate key `{k}`")));
                    }
                    out.push((k, v));
                }
                Ok(out)
            }
        }

        deserializer.deserialize_map(PairsVisitor(core::marker::PhantomData))
    }
}
