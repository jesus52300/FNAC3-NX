"""List every Sound object (-2) condition and action in the game, with params.

Usage: python tools/scan_sound.py work/game.json
"""

import json
import sys
from collections import Counter


def param_text(p):
    out = [f"code={p['code']}"]
    if p.get("ints") is not None:
        out.append(f"ints={p['ints']}")
    if p.get("text") is not None:
        out.append(f"text={p['text']!r}")
    if p.get("expr") is not None:
        out.append("expr=yes")
    return " ".join(out)


def main():
    game = json.load(open(sys.argv[1]))
    counts = Counter()
    samples = {}
    for frame_index, frame in enumerate(game["frames"]):
        for event_index, ev in enumerate(frame["events"]):
            for kind in ("conditions", "actions"):
                for c in ev[kind]:
                    if c["object_type"] != -2:
                        continue
                    key = (kind, c["num"])
                    counts[key] += 1
                    if key not in samples:
                        samples[key] = []
                    if len(samples[key]) < 3:
                        samples[key].append(
                            (
                                frame["name"],
                                event_index,
                                [param_text(p) for p in c["params"]],
                            )
                        )
    for (kind, num), count in sorted(counts.items()):
        print(f"{kind} -2/{num}: {count}")
        for name, event_index, params in samples[(kind, num)]:
            print(f"    {name} E{event_index:03d}")
            for p in params:
                print("       " + p)


if __name__ == "__main__":
    main()
