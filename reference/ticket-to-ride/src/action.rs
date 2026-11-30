//! Actions in the data format of spec section 12.1, with the names and
//! parameters of contract section 3.7.

use std::fmt;

use serde_json::Value;

use crate::error::{Error, ErrorKind};
use crate::types::{Color, Route};

/// Highest value of the `locomotives` parameter (`int 0 to 6`).
pub(crate) const MAX_LOCOMOTIVES_PARAM: u32 = 6;

/// An action without its player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionKind {
    /// `draw_face_up(face: color)`.
    DrawFaceUp { face: Color },
    /// `draw_from_deck`.
    DrawFromDeck,
    /// `claim_route(route: route, face: color, locomotives: int 0 to 6)`.
    ClaimRoute {
        route: Route,
        face: Color,
        locomotives: u32,
    },
    /// `draw_tickets`.
    DrawTickets,
    /// `keep_tickets(keep_1: bool, keep_2: bool, keep_3: bool)`.
    KeepTickets {
        keep_1: bool,
        keep_2: bool,
        keep_3: bool,
    },
    /// `pass` (U-5: legal only when nothing else is).
    Pass,
}

impl ActionKind {
    /// The action name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            ActionKind::DrawFaceUp { .. } => "draw_face_up",
            ActionKind::DrawFromDeck => "draw_from_deck",
            ActionKind::ClaimRoute { .. } => "claim_route",
            ActionKind::DrawTickets => "draw_tickets",
            ActionKind::KeepTickets { .. } => "keep_tickets",
            ActionKind::Pass => "pass",
        }
    }

    /// Arguments in declaration order, each as (name, text value, JSON
    /// value).
    fn args(&self) -> Vec<(&'static str, String, String)> {
        let enum_arg = |name: &'static str, v: &str| (name, v.to_owned(), format!("\"{v}\""));
        let plain = |name: &'static str, v: String| (name, v.clone(), v);
        match *self {
            ActionKind::DrawFaceUp { face } => vec![enum_arg("face", face.name())],
            ActionKind::ClaimRoute {
                route,
                face,
                locomotives,
            } => vec![
                enum_arg("route", route.name()),
                enum_arg("face", face.name()),
                plain("locomotives", locomotives.to_string()),
            ],
            ActionKind::KeepTickets {
                keep_1,
                keep_2,
                keep_3,
            } => vec![
                plain("keep_1", keep_1.to_string()),
                plain("keep_2", keep_2.to_string()),
                plain("keep_3", keep_3.to_string()),
            ],
            ActionKind::DrawFromDeck | ActionKind::DrawTickets | ActionKind::Pass => Vec::new(),
        }
    }

    /// The canonical text form without the seat:
    /// `claim_route(route: boston_new_york_2, face: yellow, locomotives: 0)`,
    /// `draw_tickets`.
    #[must_use]
    pub fn text(&self) -> String {
        let args = self.args();
        if args.is_empty() {
            return self.name().to_owned();
        }
        let inner: Vec<String> = args.iter().map(|(n, t, _)| format!("{n}: {t}")).collect();
        format!("{}({})", self.name(), inner.join(", "))
    }
}

/// An action of one seat (spec 12.1). Two actions are equal when player,
/// name and all arguments are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Action {
    /// The seat performing the action (1-based).
    pub player: u32,
    /// What the seat does.
    pub kind: ActionKind,
}

impl Action {
    /// An action of `player`.
    #[must_use]
    pub fn new(player: u32, kind: ActionKind) -> Self {
        Self { player, kind }
    }

    /// The canonical text form without the seat (spec 12.1).
    #[must_use]
    pub fn text(&self) -> String {
        self.kind.text()
    }

    /// A log line: `seat 1: draw_from_deck`.
    #[must_use]
    pub fn log_line(&self) -> String {
        format!("seat {}: {}", self.player, self.kind.text())
    }

    /// The JSON of spec 12.1 with keys in the order of the spec:
    /// `{"player": 2, "action": "claim_route", "args": {"route":
    /// "boston_new_york_2", "face": "yellow", "locomotives": 0}}`.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let args: Vec<String> = self
            .kind
            .args()
            .iter()
            .map(|(n, _, j)| format!("\"{n}\": {j}"))
            .collect();
        format!(
            "{{\"player\": {}, \"action\": \"{}\", \"args\": {{{}}}}}",
            self.player,
            self.kind.name(),
            args.join(", ")
        )
    }

    /// The action as a JSON value.
    #[must_use]
    pub fn to_json(&self) -> Value {
        // The string above is valid JSON by construction; the fallback
        // keeps this function total.
        serde_json::from_str(&self.to_json_string()).unwrap_or(Value::Null)
    }

    /// Parses the JSON text of an action.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::MalformedAction`] when the text is not JSON or not a
    /// well-formed action.
    pub fn from_json_str(text: &str) -> Result<Action, Error> {
        let value: Value = serde_json::from_str(text).map_err(|e| {
            Error::new(
                ErrorKind::MalformedAction,
                format!("action is not valid JSON: {e}"),
            )
        })?;
        Action::from_json(&value)
    }

    /// Reads an action from its JSON value (spec 12.1). Key order does not
    /// matter; all parameters must be present and no others, values must be
    /// in their domains.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::MalformedAction`] when the value is not a well-formed
    /// action of this game.
    pub fn from_json(value: &Value) -> Result<Action, Error> {
        let malformed = |msg: String| Error::new(ErrorKind::MalformedAction, msg);
        let obj = value
            .as_object()
            .ok_or_else(|| malformed(format!("action must be a JSON object, got {value}")))?;
        for key in obj.keys() {
            if !matches!(key.as_str(), "player" | "action" | "args") {
                return Err(malformed(format!("unknown key `{key}` in action {value}")));
            }
        }
        let player = obj
            .get("player")
            .and_then(Value::as_u64)
            .and_then(|p| u32::try_from(p).ok())
            .filter(|p| *p >= 1)
            .ok_or_else(|| malformed(format!("`player` must be a seat number in {value}")))?;
        let name = obj
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed(format!("`action` must be a string in {value}")))?;
        let args = obj
            .get("args")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed(format!("`args` must be an object in {value}")))?;

        let expected: &[&str] = match name {
            "draw_face_up" => &["face"],
            "draw_from_deck" | "draw_tickets" | "pass" => &[],
            "claim_route" => &["route", "face", "locomotives"],
            "keep_tickets" => &["keep_1", "keep_2", "keep_3"],
            other => return Err(malformed(format!("unknown action `{other}`"))),
        };
        for key in args.keys() {
            if !expected.contains(&key.as_str()) {
                return Err(malformed(format!(
                    "unknown argument `{key}` of action `{name}`"
                )));
            }
        }
        let arg = |key: &str| {
            args.get(key)
                .ok_or_else(|| malformed(format!("missing argument `{key}` of action `{name}`")))
        };
        let color = |key: &str| -> Result<Color, Error> {
            let v = arg(key)?;
            v.as_str().and_then(Color::from_name).ok_or_else(|| {
                malformed(format!(
                    "argument `{key}` of `{name}` must be a color, got {v}"
                ))
            })
        };
        let boolean = |key: &str| -> Result<bool, Error> {
            let v = arg(key)?;
            v.as_bool().ok_or_else(|| {
                malformed(format!(
                    "argument `{key}` of `{name}` must be a bool, got {v}"
                ))
            })
        };

        let kind = match name {
            "draw_face_up" => ActionKind::DrawFaceUp {
                face: color("face")?,
            },
            "draw_from_deck" => ActionKind::DrawFromDeck,
            "draw_tickets" => ActionKind::DrawTickets,
            "pass" => ActionKind::Pass,
            "claim_route" => {
                let r = arg("route")?;
                let route = r.as_str().and_then(Route::from_name).ok_or_else(|| {
                    malformed(format!(
                        "argument `route` of `claim_route` must be a route, got {r}"
                    ))
                })?;
                let face = color("face")?;
                let l = arg("locomotives")?;
                let locomotives = l
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|v| *v <= MAX_LOCOMOTIVES_PARAM)
                    .ok_or_else(|| {
                        malformed(format!(
                            "argument `locomotives` of `claim_route` must be an int 0 to 6, got {l}"
                        ))
                    })?;
                ActionKind::ClaimRoute {
                    route,
                    face,
                    locomotives,
                }
            }
            _ => ActionKind::KeepTickets {
                keep_1: boolean("keep_1")?,
                keep_2: boolean("keep_2")?,
                keep_3: boolean("keep_3")?,
            },
        };
        Ok(Action { player, kind })
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kind.text())
    }
}
