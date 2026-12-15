"""Print one frame's Sound object (-2) events, with all their parameters.

Usage: python tools/sound_events.py work/game.json 9
"""

import json
import sys
from collections import Counter

CMP = {0: "=", 1: "<>", 2: "<=", 3: "<", 4: ">=", 5: ">"}


def item_text(it):
    if it.get("int") is not None:
        return str(it["int"])
    if it.get("float") is not None:
        return str(it["float"])
    if it.get("text") is not None:
        return repr(it["text"])
    ot = it.get("object_type")
    num = it.get("num")
    idx = it.get("index")
    if ot == -1:
        return f"sys({num})"
    h = it.get("handle")
    if idx is not None:
        return f"obj{h}/{num}[{idx}]"
    return f"obj{h}/{num}"


def param_text(p):
    out = [f"code={p['code']}"]
    if p.get("ints"):
        out.append(f"ints={p['ints']}")
    if p.get("text") is not None:
        out.append(f"text={p['text']!r}")
    e = p.get("expr")
    if e:
        parts = " ".join(item_text(i) for i in e.get("items", []))
        out.append(f"expr({CMP.get(e.get('comparison'), e.get('comparison'))} {parts})")
    return " ".join(out)


def main():
    game = json.load(open(sys.argv[1]))
    frame_index = int(sys.argv[2])
    frame = game["frames"][frame_index]
    counts = Counter()
    for i, ev in enumerate(frame["events"]):
        sound = [c for kind in ("conditions", "actions") for c in ev[kind] if c["object_type"] == -2]
        if not sound:
            continue
        for c in sound:
            counts[(c["num"])] += 1
        print(f"E{i:03d} group={ev.get('group_path')} flags={ev.get('flags')}")
        for kind in ("conditions", "actions"):
            for c in ev[kind]:
                print(f"  {kind[:3]} {c['object_type']},{c['num']} oi={c['object_info']}")
                for p in c["params"]:
                    print("      " + param_text(p))
    print()
    print("counts by number:", dict(counts))


if __name__ == "__main__":
    main()
