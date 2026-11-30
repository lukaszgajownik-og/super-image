//! The transcribed data equals `docs/games/ticket-to-ride.data.json`
//! (contract 2.1: the checksums of `checks` are the minimum).

use std::collections::BTreeMap;

use rs_reference_ttr::{City, Color, Route, Ticket, card_face, route_points};
use serde_json::Value;

/// The data file, read at run time so that the crate builds without
/// `docs/` (scratch copies of the workspace in the rs-cli tests).
fn data() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/games/ticket-to-ride.data.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).expect("the data file is JSON")
}

fn array<'a>(v: &'a Value, key: &str) -> &'a Vec<Value> {
    v[key]
        .as_array()
        .unwrap_or_else(|| panic!("`{key}` is an array"))
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("`{key}` is a string in {v}"))
}

fn u64_of(v: &Value, key: &str) -> u64 {
    v[key]
        .as_u64()
        .unwrap_or_else(|| panic!("`{key}` is a number in {v}"))
}

// US-202: cities in canonical order.
#[test]
fn us202_cities_match_json() {
    let d = data();
    let json: Vec<&str> = array(&d, "cities")
        .iter()
        .map(|c| str_of(c, "id"))
        .collect();
    let ours: Vec<&str> = City::all().map(City::name).collect();
    assert_eq!(ours, json);
    for (i, c) in array(&d, "cities").iter().enumerate() {
        assert_eq!(u64_of(c, "index") as usize, i);
    }
    let mut sorted = ours.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ours, "cities are in ascending ASCII order");
}

// US-202: every route field (id, cities, length, color, twin).
#[test]
fn us202_routes_match_json() {
    let d = data();
    let routes = array(&d, "routes");
    assert_eq!(routes.len(), Route::all().count());
    for (r, j) in Route::all().zip(routes) {
        assert_eq!(u64_of(j, "index") as usize, r.index());
        assert_eq!(r.name(), str_of(j, "id"));
        let (a, b) = r.cities();
        assert_eq!(a.name(), str_of(j, "a"));
        assert_eq!(b.name(), str_of(j, "b"));
        assert!(a < b, "{r}: a before b");
        assert_eq!(u64::from(r.length()), u64_of(j, "length"));
        assert_eq!(r.color().name(), str_of(j, "color"));
        assert!(r.color() == Color::Gray || r.color().is_plain_color());
        let twin = j["twin"].as_str();
        assert_eq!(r.twin().map(Route::name), twin, "twin of {r}");
        if let Some(t) = r.twin() {
            assert_eq!(t.twin(), Some(r), "twin of the twin of {r}");
            assert_eq!(t.cities(), r.cities());
        }
    }
}

// US-202: every ticket field.
#[test]
fn us202_tickets_match_json() {
    let d = data();
    let tickets = array(&d, "tickets");
    assert_eq!(tickets.len(), Ticket::all().count());
    for (t, j) in Ticket::all().zip(tickets) {
        assert_eq!(u64_of(j, "index") as usize, t.index());
        assert_eq!(t.name(), str_of(j, "id"));
        let (a, b) = t.cities();
        assert_eq!(a.name(), str_of(j, "a"));
        assert_eq!(b.name(), str_of(j, "b"));
        assert_eq!(t.points() as u64, u64_of(j, "points"));
        assert_eq!(u64::from(t.component_id()), 110 + t.index() as u64);
    }
}

// US-202: components in id order (contract 3.2).
#[test]
fn us202_components_match_json() {
    let d = data();
    let comps = array(&d, "components");
    assert_eq!(comps.len(), 140);
    for c in comps {
        let id = u64_of(c, "id") as u32;
        let kind = str_of(c, "kind");
        let face = str_of(c, "face");
        match kind {
            "train_card" | "locomotive" => {
                assert_eq!(card_face(id).map(Color::name), Some(face), "card {id}");
                assert_eq!(kind == "locomotive", face == "locomotive");
            }
            "ticket" => {
                let t = Ticket::from_name(face).expect("ticket");
                assert_eq!(t.component_id(), id);
                assert_eq!(card_face(id), None);
            }
            other => panic!("unknown kind {other}"),
        }
    }
}

// US-202: domains and constants.
#[test]
fn us202_domains_and_constants_match_json() {
    let d = data();
    let colors: Vec<&str> = array(&d, "colors")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let faces: Vec<&str> = array(&d, "card_faces")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let route_colors: Vec<&str> = array(&d, "route_colors")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let all: Vec<&str> = Color::ALL.iter().map(|c| c.name()).collect();
    assert_eq!(all[..8], colors[..]);
    assert_eq!(all[..9], faces[..]);
    let mut rc: Vec<&str> = all[..8].to_vec();
    rc.push("gray");
    assert_eq!(rc, route_colors);
    for (len, pts) in d["route_points"].as_object().expect("object") {
        let len: u32 = len.parse().expect("length");
        assert_eq!(i64::from(route_points(len)), pts.as_i64().expect("points"));
    }
    let k = &d["constants"];
    assert_eq!(u64_of(k, "cards_per_color"), 12);
    assert_eq!(u64_of(k, "locomotives"), 14);
    assert_eq!(
        u64_of(k, "trains_per_player"),
        u64::from(rs_reference_ttr::TRAINS_PER_PLAYER)
    );
    assert_eq!(
        u64_of(k, "market_size"),
        u64::from(rs_reference_ttr::MARKET_SIZE)
    );
    assert_eq!(u64_of(k, "longest_path_bonus"), 10);
    assert_eq!(
        u64_of(k, "max_turns_default"),
        u64::from(rs_reference_ttr::Params::MAX_TURNS_DEFAULT)
    );
    assert_eq!(u64_of(&d["players"], "min"), 2);
    assert_eq!(u64_of(&d["players"], "max"), 5);
}

// US-202: the checksums of `checks` (contract 2.3), from our tables.
#[test]
fn us202_checksums() {
    let d = data();
    let checks = &d["checks"];
    assert_eq!(City::all().count() as u64, u64_of(checks, "cities"));
    assert_eq!(Route::all().count() as u64, u64_of(checks, "routes"));
    assert_eq!(Ticket::all().count() as u64, u64_of(checks, "tickets"));
    let pairs: std::collections::BTreeSet<_> = Route::all().map(|r| r.cities()).collect();
    assert_eq!(pairs.len() as u64, u64_of(checks, "city_pairs_with_routes"));
    let doubles = Route::all().filter(|r| r.twin().is_some()).count() / 2;
    assert_eq!(doubles as u64, u64_of(checks, "double_route_pairs"));
    let total: u32 = Route::all().map(Route::length).sum();
    assert_eq!(u64::from(total), u64_of(checks, "total_length"));
    let mut length_by_color: BTreeMap<&str, u64> = BTreeMap::new();
    let mut routes_by_color: BTreeMap<&str, u64> = BTreeMap::new();
    let mut by_length: BTreeMap<String, u64> = BTreeMap::new();
    for r in Route::all() {
        *length_by_color.entry(r.color().name()).or_default() += u64::from(r.length());
        *routes_by_color.entry(r.color().name()).or_default() += 1;
        *by_length.entry(r.length().to_string()).or_default() += 1;
    }
    let as_map = |v: &Value| -> BTreeMap<String, u64> {
        v.as_object()
            .expect("object")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_u64().expect("number")))
            .collect()
    };
    let owned = |m: BTreeMap<&str, u64>| -> BTreeMap<String, u64> {
        m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    };
    assert_eq!(owned(length_by_color), as_map(&checks["length_by_color"]));
    assert_eq!(owned(routes_by_color), as_map(&checks["routes_by_color"]));
    assert_eq!(by_length, as_map(&checks["routes_by_length"]));
    let ticket_points: i32 = Ticket::all().map(Ticket::points).sum();
    assert_eq!(ticket_points as u64, u64_of(checks, "ticket_points_total"));
    let route_pts: i32 = Route::all().map(Route::points).sum();
    assert_eq!(route_pts as u64, u64_of(checks, "route_points_total"));
}

// US-202: identifiers are disjoint and well formed (contract 2.2).
#[test]
fn us202_identifiers() {
    let mut names = std::collections::BTreeSet::new();
    let all = City::all()
        .map(City::name)
        .chain(Route::all().map(Route::name))
        .chain(Ticket::all().map(Ticket::name));
    for n in all {
        assert!(names.insert(n), "duplicate identifier {n}");
        assert!(n.len() <= 64);
        assert!(n.starts_with(|c: char| c.is_ascii_lowercase()));
        assert!(
            n.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        );
    }
    for (i, r) in Route::all().enumerate() {
        assert_eq!(Route::from_name(r.name()), Some(r));
        assert_eq!(Route::from_index(i), Some(r));
    }
    assert_eq!(Route::from_index(100), None);
    assert_eq!(Route::from_name("nowhere"), None);
}
