//! Domains of the contract (section 3.1) and handles on the map data.

use std::fmt;

use crate::data::{CITIES, CITY_COUNT, ROUTE_COUNT, ROUTES, TICKET_COUNT, TICKETS};

/// The `color` domain in canonical order (contract 3.1 and point 7 of the
/// orchestrator's decisions): the eight colors alphabetically, then `locomotive`, then
/// `gray`. Card faces are the first nine values; route colors are the eight
/// colors and `gray`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Color {
    Black,
    Blue,
    Green,
    Orange,
    Pink,
    Red,
    White,
    Yellow,
    Locomotive,
    Gray,
}

impl Color {
    /// All ten values in canonical order: the order of the candidates of
    /// the `face` parameter.
    pub const ALL: [Color; 10] = [
        Color::Black,
        Color::Blue,
        Color::Green,
        Color::Orange,
        Color::Pink,
        Color::Red,
        Color::White,
        Color::Yellow,
        Color::Locomotive,
        Color::Gray,
    ];

    /// The value as written in actions (spec 12.1).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Color::Black => "black",
            Color::Blue => "blue",
            Color::Green => "green",
            Color::Orange => "orange",
            Color::Pink => "pink",
            Color::Red => "red",
            Color::White => "white",
            Color::Yellow => "yellow",
            Color::Locomotive => "locomotive",
            Color::Gray => "gray",
        }
    }

    /// The value with this name, if any.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Color> {
        Color::ALL.into_iter().find(|c| c.name() == name)
    }

    /// Position in canonical order (0..10).
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// Whether some train card has this face (every value but `gray`).
    #[must_use]
    pub fn is_card_face(self) -> bool {
        self != Color::Gray
    }

    /// Whether this is one of the eight colors (not `locomotive`, not
    /// `gray`).
    #[must_use]
    pub fn is_plain_color(self) -> bool {
        !matches!(self, Color::Locomotive | Color::Gray)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The decision steps of a turn (contract 3.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    ChooseTickets,
    Main,
    SecondDraw,
}

impl Step {
    /// The step name of the contract.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Step::ChooseTickets => "choose_tickets",
            Step::Main => "main",
            Step::SecondDraw => "second_draw",
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A city of the map (contract 2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct City(u8);

impl City {
    /// Number of cities.
    pub const COUNT: usize = CITY_COUNT;

    /// The city at this position in canonical order.
    #[must_use]
    pub fn from_index(index: usize) -> Option<City> {
        if index < CITY_COUNT {
            u8::try_from(index).ok().map(City)
        } else {
            None
        }
    }

    /// The city with this identifier.
    #[must_use]
    pub fn from_name(name: &str) -> Option<City> {
        CITIES
            .iter()
            .position(|c| *c == name)
            .and_then(City::from_index)
    }

    /// All cities in canonical order.
    pub fn all() -> impl Iterator<Item = City> {
        (0..CITY_COUNT).filter_map(City::from_index)
    }

    /// Position in canonical order.
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The identifier.
    #[must_use]
    pub fn name(self) -> &'static str {
        CITIES.get(self.index()).copied().unwrap_or("")
    }
}

/// A track segment (the `route` domain, contract 2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Route(u8);

impl Route {
    /// Number of routes.
    pub const COUNT: usize = ROUTE_COUNT;

    /// The route at this position in canonical order.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Route> {
        if index < ROUTE_COUNT {
            u8::try_from(index).ok().map(Route)
        } else {
            None
        }
    }

    /// The route with this identifier.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Route> {
        ROUTES
            .iter()
            .position(|r| r.id == name)
            .and_then(Route::from_index)
    }

    /// All routes in canonical order.
    pub fn all() -> impl Iterator<Item = Route> {
        (0..ROUTE_COUNT).filter_map(Route::from_index)
    }

    /// Position in canonical order.
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    fn data(self) -> Option<&'static crate::data::RouteData> {
        ROUTES.get(self.index())
    }

    /// The identifier.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.data().map_or("", |r| r.id)
    }

    /// Number of spaces (1 to 6).
    #[must_use]
    pub fn length(self) -> u32 {
        self.data().map_or(0, |r| u32::from(r.length))
    }

    /// Color of the route: one of the eight colors or `gray`.
    #[must_use]
    pub fn color(self) -> Color {
        self.data().map_or(Color::Gray, |r| r.color)
    }

    /// The other route of a double pair, if any.
    #[must_use]
    pub fn twin(self) -> Option<Route> {
        self.data()
            .and_then(|r| r.twin)
            .and_then(|t| Route::from_index(usize::from(t)))
    }

    /// The two cities, the first one earlier in canonical order.
    #[must_use]
    pub fn cities(self) -> (City, City) {
        self.data()
            .map_or((City(0), City(0)), |r| (City(r.a), City(r.b)))
    }

    /// Points for claiming a route of this length (contract 3.1).
    #[must_use]
    pub fn points(self) -> i32 {
        route_points(self.length())
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `route_points(L)` of contract 3.1.
#[must_use]
pub fn route_points(length: u32) -> i32 {
    match length {
        1 => 1,
        2 => 2,
        3 => 4,
        4 => 7,
        5 => 10,
        6 => 15,
        _ => 0,
    }
}

/// A destination ticket (the `ticket` domain, contract 2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticket(u8);

impl Ticket {
    /// Number of tickets.
    pub const COUNT: usize = TICKET_COUNT;

    /// The ticket at this position in canonical order.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Ticket> {
        if index < TICKET_COUNT {
            u8::try_from(index).ok().map(Ticket)
        } else {
            None
        }
    }

    /// The ticket with this identifier.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Ticket> {
        TICKETS
            .iter()
            .position(|t| t.id == name)
            .and_then(Ticket::from_index)
    }

    /// All tickets in canonical order.
    pub fn all() -> impl Iterator<Item = Ticket> {
        (0..TICKET_COUNT).filter_map(Ticket::from_index)
    }

    /// Position in canonical order.
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    fn data(self) -> Option<&'static crate::data::TicketData> {
        TICKETS.get(self.index())
    }

    /// The identifier.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.data().map_or("", |t| t.id)
    }

    /// The two cities.
    #[must_use]
    pub fn cities(self) -> (City, City) {
        self.data()
            .map_or((City(0), City(0)), |t| (City(t.a), City(t.b)))
    }

    /// Points won if completed, lost otherwise.
    #[must_use]
    pub fn points(self) -> i32 {
        self.data().map_or(0, |t| i32::from(t.points))
    }

    /// Component id of the ticket in contract 3.2 (110 + index).
    #[must_use]
    pub fn component_id(self) -> u32 {
        110 + u32::from(self.0)
    }
}

impl fmt::Display for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
