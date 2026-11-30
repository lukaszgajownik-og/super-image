import json, sys
d = json.load(open(sys.argv[1], encoding="utf-8"))
print("| # | `city` | Nazwa |")
print("|---|---|---|")
for c in d["cities"]:
    print(f"| {c['index']} | `{c['id']}` | {c['name']} |")
print()
print("| # | `route` | a | b | Długość | Kolor | Bliźniacza |")
print("|---|---|---|---|---|---|---|")
for r in d["routes"]:
    tw = f"`{r['twin']}`" if r["twin"] else ""
    print(f"| {r['index']} | `{r['id']}` | `{r['a']}` | `{r['b']}` | {r['length']} | {r['color']} | {tw} |")
print()
print("| # | Id komponentu | Bilet | a | b | Punkty |")
print("|---|---|---|---|---|---|")
for t in d["tickets"]:
    print(f"| {t['index']} | {110 + t['index']} | `{t['id']}` | `{t['a']}` | `{t['b']}` | {t['points']} |")
