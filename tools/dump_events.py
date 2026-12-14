"""Print every parameter of a frame's events in a readable form.

Usage: python tools/dump_events.py work/game.json 4 13 61
"""

import json
import sys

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


def expr_text(e):
    if not e:
        return ""
    parts = [item_text(i) for i in e.get("items", [])]
    return " ".join(parts)


def param_text(p):
    out = [f"code={p['code']}"]
    if p.get("ints"):
        out.append(f"ints={p['ints']}")
    if p.get("text") is not None:
        out.append(f"text={p['text']!r}")
    e = p.get("expr")
    if e:
        out.append(f"expr({CMP.get(e.get('comparison'), e.get('comparison'))} {expr_text(e)})")
    return " ".join(out)


def main():
    path, frame = sys.argv[1], int(sys.argv[2])
    only = {int(a) for a in sys.argv[3:]}
    game = json.load(open(path))
    events = game["frames"][frame]["events"]
    for i, ev in enumerate(events):
        if only and i not in only:
            continue
        print(f"E{i:03d} group={ev.get('group_path')} flags={ev.get('flags')}")
        for kind in ("conditions", "actions"):
            for c in ev[kind]:
                print(
                    f"  {kind[:3]} {c['object_type']},{c['num']} oi={c['object_info']}"
                    f" flags={c.get('flags')} other={c.get('other_flags')}"
                )
                for p in c["params"]:
                    print("      " + param_text(p))


if __name__ == "__main__":
    main()
