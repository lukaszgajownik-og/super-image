# US-207 D-1 D-11: the sketch of docs/dsl-spec.md section 17.2 with its
# invented data replaced by the data of docs/games/ticket-to-ride.data.json,
# so that the constructs of US-207 can be run against the contract of
# docs/games/ticket-to-ride.md part 3. Only data lines change: every rule
# line of the sketch stays as written. Each replacement must match exactly
# once, so a change of the sketch shows up here instead of silently not
# applying. Private test data (US-206): never publish. Standard library only.

import re

# Names of the sketch -> names of section 3.3 of the contract.
COUNTER_NAMES = {
    "score": "score", "trains_left": "trains_left", "claimed_by": "claimed_by",
    "end_turn": "end_turn", "passes": "passes", "tickets_completed": "tickets_completed",
    "trail_length": "longest_path", "trail_bonus": "longest_bonus",
}
# The edge type is `track`, the action parameter `route` (contract 3.1).


def replace_once(text, old, new):
    n = text.count(old)
    if n != 1:
        raise AssertionError("sketch mapping: %r occurs %d times" % (old[:60], n))
    return text.replace(old, new)


def replace_block(text, start, end, new_body):
    """Replace the lines strictly between the line `start` and the next `end`."""
    i = text.index(start) + len(start)
    if text.count(start) != 1:
        raise AssertionError("sketch mapping: %r is not unique" % start)
    j = text.index(end, i)
    return text[:i] + new_body + text[j:]


def map_sketch(sketch, data):
    t = sketch
    colors = list(data["colors"])
    t = replace_once(t, "players {\n  count: 2\n}", "players {\n  count: 2 to %d\n}" % data["players"]["max"])
    t = replace_once(t, "param starting_trains: int 3 to 99 = 20",
                     "param starting_trains: int 3 to 99 = %d" % data["constants"]["trains_per_player"])
    t = replace_once(t, "enum color { red, blue, green, locomotive, gray }",
                     "enum color { %s }" % ", ".join(colors + ["locomotive", "gray"]))
    c = data["constants"]
    rows = "".join("    %s: %d\n" % (x, c["cards_per_color"]) for x in colors)
    rows += "    locomotive: %d\n    gray: 0\n" % c["locomotives"]
    t = replace_block(t, "table train_copies(face: color): int 0 to 20 {\n", "  }\n", rows)
    pts = data["route_points"]
    t = replace_once(t, "table track_points(length: int 1 to 4): int 1 to 10 {",
                     "table track_points(length: int 1 to 6): int 1 to %d {" % max(pts.values()))
    t = replace_block(t, "table track_points(length: int 1 to 6): int 1 to %d {\n" % max(pts.values()), "  }\n",
                      "".join("    %d: %d\n" % (int(k), pts[k]) for k in sorted(pts, key=int)))
    tickets = sorted(data["tickets"], key=lambda x: x["index"])
    t = replace_block(t, "    faces {\n", "    }\n",
                      "".join("      %s, %s, %d\n" % (x["a"], x["b"], x["points"]) for x in tickets))
    t = replace_once(t, "counter tickets_completed per player: int 0 to 6 = 0",
                     "counter tickets_completed per player: int 0 to %d = 0" % len(tickets))
    cities = [x["id"] for x in sorted(data["cities"], key=lambda x: x["index"])]
    t = replace_once(t, "node town { ashford, bramble, corrin, dunmore }", "node town { %s }" % ", ".join(cities))
    routes = sorted(data["routes"], key=lambda x: x["index"])
    t = replace_once(t, "edge track(length: int 1 to 4, color: color) {",
                     "edge track(length: int 1 to 6, color: color) {")
    t = replace_block(t, "edge track(length: int 1 to 6, color: color) {\n", "    }\n",
                      "".join("      %s: %s, %s, %d, %s\n" % (r["id"], r["a"], r["b"], r["length"], r["color"])
                              for r in routes))
    t = replace_once(t, "action claim_route(route: track, face: color, locomotives: int 0 to 4) {",
                     "action claim_route(route: track, face: color, locomotives: int 0 to 6) {")
    return t


def rule_lines(text):
    """The lines of a file that are not data: used to show that the mapping
    changed only data lines."""
    out = []
    skip = 0
    for line in text.split("\n"):
        s = line.strip()
        if re.match(r"^(table|edge|faces)\b.*\{$", s) or s == "faces {":
            out.append(re.sub(r"\d+", "N", s))
            skip = 1
            continue
        if skip and s == "}":
            skip = 0
        if skip:
            continue
        if s.startswith("///") or s.startswith("node town") or s.startswith("enum color") or s.startswith("count: 2"):
            continue
        out.append(re.sub(r"\b\d+\b", "N", s))
    return out
