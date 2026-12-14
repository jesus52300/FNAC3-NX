"""Scan the decompiled game for uses of object expression 27 and action 2/65.

Prints object names so we can infer what expression 27 means.
"""

import json
import sys
from collections import Counter

game = json.load(open(sys.argv[1] if len(sys.argv) > 1 else "work/game.json"))
names = {o["handle"]: o["name"] for o in game["objects"]}

CMP = {0: "=", 1: "<>", 2: "<", 3: "<=", 4: ">", 5: ">="}


def exprs(e):
    out = []
    if not e:
        return out
    for it in e.get("items", []):
        out.append(it)
    return out


def is27(it):
    return it.get("object_type") == 2 and it.get("num") == 27


stats = Counter()
examples = []

for f in game["frames"]:
    for ei, ev in enumerate(f["events"]):
        for cond in ev["conditions"] + ev["actions"]:
            for p in cond["params"]:
                e = p.get("expr")
                if e and any(is27(i) for i in exprs(e)):
                    item = next(i for i in exprs(e) if is27(i))
                    partner = [i for i in exprs(e) if not is27(i)]
                    val = [(i.get("int"), i.get("float")) for i in partner]
                    key = (cond["object_type"], cond["num"], cond["object_info"])
                    stats[key] += 1
                    if len(examples) < 40:
                        examples.append(
                            (
                                f["name"],
                                ei,
                                "cond" if cond in ev["conditions"] else "act",
                                key,
                                names.get(cond["object_info"], cond["object_info"]),
                                names.get(item.get("handle"), item.get("handle")),
                                CMP.get(e.get("comparison")),
                                val,
                            )
                        )

for e in examples:
    print(e)
print()
for k, n in stats.most_common(40):
    print(k, names.get(k[2], k[2]), n)
