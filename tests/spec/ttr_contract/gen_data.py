import json, sys

NAMES = {
 "atlanta":"Atlanta","boston":"Boston","calgary":"Calgary","charleston":"Charleston","chicago":"Chicago",
 "dallas":"Dallas","denver":"Denver","duluth":"Duluth","el_paso":"El Paso","helena":"Helena","houston":"Houston",
 "kansas_city":"Kansas City","las_vegas":"Las Vegas","little_rock":"Little Rock","los_angeles":"Los Angeles",
 "miami":"Miami","montreal":"Montreal","nashville":"Nashville","new_orleans":"New Orleans","new_york":"New York",
 "oklahoma_city":"Oklahoma City","omaha":"Omaha","phoenix":"Phoenix","pittsburgh":"Pittsburgh","portland":"Portland",
 "raleigh":"Raleigh","saint_louis":"Saint Louis","salt_lake_city":"Salt Lake City","san_francisco":"San Francisco",
 "santa_fe":"Santa Fe","sault_st_marie":"Sault St. Marie","seattle":"Seattle","toronto":"Toronto",
 "vancouver":"Vancouver","washington":"Washington","winnipeg":"Winnipeg"}
CITIES = sorted(NAMES)
assert len(CITIES) == 36

# (a, b, length, [colors]); two colors = double route
R = [
("vancouver","calgary",3,["gray"]),
("vancouver","seattle",1,["gray","gray"]),
("seattle","calgary",4,["gray"]),
("seattle","helena",6,["yellow"]),
("seattle","portland",1,["gray","gray"]),
("portland","san_francisco",5,["green","pink"]),
("portland","salt_lake_city",6,["blue"]),
("calgary","winnipeg",6,["white"]),
("calgary","helena",4,["gray"]),
("helena","winnipeg",4,["blue"]),
("helena","duluth",6,["orange"]),
("helena","omaha",5,["red"]),
("helena","denver",4,["green"]),
("helena","salt_lake_city",3,["pink"]),
("winnipeg","duluth",4,["black"]),
("winnipeg","sault_st_marie",6,["gray"]),
("duluth","sault_st_marie",3,["gray"]),
("duluth","toronto",6,["pink"]),
("duluth","chicago",3,["red"]),
("duluth","omaha",2,["gray","gray"]),
("sault_st_marie","montreal",5,["black"]),
("sault_st_marie","toronto",2,["gray"]),
("montreal","boston",2,["gray","gray"]),
("montreal","new_york",3,["blue"]),
("montreal","toronto",3,["gray"]),
("toronto","pittsburgh",2,["gray"]),
("toronto","chicago",4,["white"]),
("boston","new_york",2,["yellow","red"]),
("new_york","pittsburgh",2,["white","green"]),
("new_york","washington",2,["orange","black"]),
("pittsburgh","washington",2,["gray"]),
("pittsburgh","chicago",3,["orange","black"]),
("pittsburgh","saint_louis",5,["green"]),
("pittsburgh","nashville",4,["yellow"]),
("pittsburgh","raleigh",2,["gray"]),
("washington","raleigh",2,["gray","gray"]),
("raleigh","nashville",3,["black"]),
("raleigh","atlanta",2,["gray","gray"]),
("raleigh","charleston",2,["gray"]),
("charleston","atlanta",2,["gray"]),
("charleston","miami",4,["pink"]),
("atlanta","miami",5,["blue"]),
("atlanta","nashville",1,["gray"]),
("atlanta","new_orleans",4,["yellow","orange"]),
("miami","new_orleans",6,["red"]),
("chicago","omaha",4,["blue"]),
("chicago","saint_louis",2,["green","white"]),
("saint_louis","kansas_city",2,["blue","pink"]),
("saint_louis","nashville",2,["gray"]),
("saint_louis","little_rock",2,["gray"]),
("nashville","little_rock",3,["white"]),
("little_rock","new_orleans",3,["green"]),
("little_rock","dallas",2,["gray"]),
("little_rock","oklahoma_city",2,["gray"]),
("new_orleans","houston",2,["gray"]),
("houston","dallas",1,["gray","gray"]),
("houston","el_paso",6,["green"]),
("dallas","oklahoma_city",2,["gray","gray"]),
("dallas","el_paso",4,["red"]),
("oklahoma_city","kansas_city",2,["gray","gray"]),
("oklahoma_city","el_paso",5,["yellow"]),
("oklahoma_city","santa_fe",3,["blue"]),
("oklahoma_city","denver",4,["red"]),
("kansas_city","omaha",1,["gray","gray"]),
("kansas_city","denver",4,["black","orange"]),
("omaha","denver",4,["pink"]),
("denver","santa_fe",2,["gray"]),
("denver","phoenix",5,["white"]),
("denver","salt_lake_city",3,["red","yellow"]),
("santa_fe","el_paso",2,["gray"]),
("santa_fe","phoenix",3,["gray"]),
("el_paso","phoenix",3,["gray"]),
("el_paso","los_angeles",6,["black"]),
("phoenix","los_angeles",3,["gray"]),
("los_angeles","las_vegas",2,["gray"]),
("los_angeles","san_francisco",3,["yellow","pink"]),
("san_francisco","salt_lake_city",5,["orange","white"]),
("salt_lake_city","las_vegas",3,["orange"]),
]
T = [
("boston","miami",12),("calgary","phoenix",13),("calgary","salt_lake_city",7),("chicago","new_orleans",7),
("chicago","santa_fe",9),("dallas","new_york",11),("denver","el_paso",4),("denver","pittsburgh",11),
("duluth","el_paso",10),("duluth","houston",8),("helena","los_angeles",8),("kansas_city","houston",5),
("los_angeles","chicago",16),("los_angeles","miami",20),("los_angeles","new_york",21),("montreal","atlanta",9),
("montreal","new_orleans",13),("new_york","atlanta",6),("portland","nashville",17),("portland","phoenix",11),
("san_francisco","atlanta",17),("sault_st_marie","nashville",8),("sault_st_marie","oklahoma_city",9),
("seattle","los_angeles",9),("seattle","new_york",22),("toronto","miami",10),("vancouver","montreal",20),
("vancouver","santa_fe",13),("winnipeg","houston",12),("winnipeg","little_rock",11),
]
COLORS = sorted(["pink","white","blue","yellow","orange","black","red","green"])
FACES = COLORS + ["locomotive"]
CORDER = {c: i for i, c in enumerate(COLORS + ["gray"])}

pairs = set()
routes = []
for a, b, l, cs in R:
    assert a in NAMES and b in NAMES and a != b, (a, b)
    a, b = sorted([a, b])
    assert (a, b) not in pairs, (a, b)
    pairs.add((a, b))
    assert 1 <= l <= 6
    for c in cs:
        assert c in CORDER
    cs = sorted(cs, key=lambda c: CORDER[c])
    base = f"{a}_{b}"
    if len(cs) == 1:
        routes.append(dict(id=base, a=a, b=b, length=l, color=cs[0], twin=None))
    else:
        assert len(cs) == 2
        routes.append(dict(id=base, a=a, b=b, length=l, color=cs[0], twin=base + "_2"))
        routes.append(dict(id=base + "_2", a=a, b=b, length=l, color=cs[1], twin=base))
routes.sort(key=lambda r: (r["a"], r["b"], r["id"]))
for i, r in enumerate(routes):
    r["index"] = i
ids = [r["id"] for r in routes]
assert len(set(ids)) == len(ids)
tickets = []
for a, b, p in T:
    a, b = sorted([a, b])
    assert (a, b) not in pairs, ("ticket is a route", a, b)
    tickets.append(dict(id=f"{a}_{b}", a=a, b=b, points=p))
tickets.sort(key=lambda t: (t["a"], t["b"]))
assert len({t["id"] for t in tickets}) == 30
assert not (set(t["id"] for t in tickets) & set(ids))
assert not (set(t["id"] for t in tickets) & set(CITIES))
assert not (set(ids) & set(CITIES))
assert all(len(x) <= 64 for x in ids + CITIES + [t["id"] for t in tickets])
for i, t in enumerate(tickets):
    t["index"] = i

adj = {c: set() for c in CITIES}
for r in routes:
    adj[r["a"]].add(r["b"])
    adj[r["b"]].add(r["a"])
seen = {CITIES[0]}
st = [CITIES[0]]
while st:
    x = st.pop()
    for y in adj[x]:
        if y not in seen:
            seen.add(y)
            st.append(y)
assert seen == set(CITIES)

POINTS = {1: 1, 2: 2, 3: 4, 4: 7, 5: 10, 6: 15}
components = []
cid = 0
for c in COLORS:
    for k in range(12):
        components.append(dict(id=cid, kind="train_card", face=c, copy=k + 1))
        cid += 1
for k in range(14):
    components.append(dict(id=cid, kind="locomotive", face="locomotive", copy=k + 1))
    cid += 1
for t in tickets:
    components.append(dict(id=cid, kind="ticket", face=t["id"], copy=1))
    cid += 1
assert cid == 140

stats = dict(
    cities=len(CITIES),
    city_pairs_with_routes=len(pairs),
    routes=len(routes),
    double_route_pairs=sum(1 for r in routes if r["twin"] and not r["id"].endswith("_2")),
    total_length=sum(r["length"] for r in routes),
    length_by_color={c: sum(r["length"] for r in routes if r["color"] == c) for c in COLORS + ["gray"]},
    routes_by_color={c: sum(1 for r in routes if r["color"] == c) for c in COLORS + ["gray"]},
    routes_by_length={str(l): sum(1 for r in routes if r["length"] == l) for l in range(1, 7)},
    tickets=len(tickets),
    ticket_points_total=sum(t["points"] for t in tickets),
    route_points_total=sum(POINTS[r["length"]] for r in routes),
)
data = {
    "status": "PRIVATE TEST DATA: facts of a published board game (Ticket to Ride, USA map, base game), kept only as test data of the Rulesmith corpus. Never publish (PRD: Korpus gier testowych, decision 6).",
    "contract": "docs/games/ticket-to-ride.md",
    "version": 1,
    "players": {"min": 2, "max": 5},
    "constants": {
        "cards_per_color": 12,
        "locomotives": 14,
        "trains_per_player": 45,
        "initial_hand": 4,
        "market_size": 5,
        "market_locomotive_limit": 3,
        "market_max_resets": 3,
        "initial_tickets": 3,
        "initial_keep_min": 2,
        "tickets_per_draw": 3,
        "keep_min": 1,
        "last_round_trains": 2,
        "longest_path_bonus": 10,
        "double_routes_min_players": 4,
        "max_turns_default": 1000,
    },
    "colors": COLORS,
    "card_faces": FACES,
    "route_colors": COLORS + ["gray"],
    "route_points": {str(k): v for k, v in POINTS.items()},
    "cities": [dict(index=i, id=c, name=NAMES[c]) for i, c in enumerate(CITIES)],
    "routes": [dict(index=r["index"], id=r["id"], a=r["a"], b=r["b"], length=r["length"], color=r["color"], twin=r["twin"]) for r in routes],
    "tickets": [dict(index=t["index"], id=t["id"], a=t["a"], b=t["b"], points=t["points"]) for t in tickets],
    "components": components,
    "checks": stats,
}


def dump(data):
    # Compact one object per line for arrays of records, readable diffs.
    lines = ["{"]
    keys = list(data)
    for i, k in enumerate(keys):
        v = data[k]
        comma = "," if i < len(keys) - 1 else ""
        if isinstance(v, list) and v and isinstance(v[0], dict):
            lines.append(f'  "{k}": [')
            for j, item in enumerate(v):
                c2 = "," if j < len(v) - 1 else ""
                lines.append("    " + json.dumps(item, ensure_ascii=False) + c2)
            lines.append("  ]" + comma)
        else:
            lines.append(f'  "{k}": ' + json.dumps(v, ensure_ascii=False) + comma)
    lines.append("}")
    return "\n".join(lines) + "\n"


text = dump(data)
json.loads(text)
with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as f:
    f.write(text)
print(json.dumps(stats, indent=1))
