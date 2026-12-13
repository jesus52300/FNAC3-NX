#!/usr/bin/env python3
"""Audit the decompiled game data against the runtime's opcode tables.

Reads work/game.json (or --game) and writes:
  work/audit.md          summary, frame list, missing opcodes
  work/audit_events.txt  every frame's events in readable form

No external packages. Multiplatform.
"""
import argparse
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_GAME = ROOT / "work" / "game.json"
EVENT_RS = ROOT / "crates" / "fusion-core" / "src" / "event.rs"

OBJECT_TYPES = {
    0: "Quick Backdrop",
    1: "Backdrop",
    2: "Active",
    3: "String",
    7: "Counter",
    32: "Extension",
}


def read_implemented(path: Path) -> dict:
    text = path.read_text(encoding="utf-8")
    out = {}
    for name in ("CONDITIONS", "ACTIONS", "EXPRESSIONS"):
        match = re.search(
            r"pub const IMPLEMENTED_" + name + r":\s*&\[\(i16,\s*i16\)\]\s*=\s*&\[(.*?)\];",
            text,
            re.S,
        )
        pairs = set()
        if match:
            for a, b in re.findall(r"\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)", match.group(1)):
                pairs.add((int(a), int(b)))
        out[name] = pairs
    # The constant lists are not complete. The real dispatch lives in the
    # match arms of eval_condition/do_action, so add every pair found there.
    for name, marker in (("CONDITIONS", "fn eval_condition(&"), ("ACTIONS", "fn do_action(&")):
        start = text.find(marker)
        if start < 0:
            continue
        end = text.find("\n    fn ", start + len(marker))
        if end < 0:
            end = len(text)
        for a, b in re.findall(r"\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)", text[start:end]):
            out[name].add((int(a), int(b)))
    # Create Object is handled in its own match arm, not in the declared list.
    out["ACTIONS"].add((-5, 0))
    return out


def opcode_key(item):
    return (item.get("object_type", 0), item.get("num", 0))


def fmt_params(params):
    parts = []
    for param in params or []:
        bits = []
        if param.get("ints"):
            bits.append("i=" + ",".join(str(v) for v in param["ints"]))
        if param.get("text"):
            bits.append("t=" + repr(param["text"]))
        if param.get("code") is not None and not bits:
            bits.append("c=" + str(param["code"]))
        if bits:
            parts.append((param.get("code"), " ".join(bits)))
    return " ".join(f"[{code}:{body}]" for code, body in parts)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--game", type=Path, default=DEFAULT_GAME)
    parser.add_argument("--out", type=Path, default=ROOT / "work")
    args = parser.parse_args()

    game = json.loads(args.game.read_text(encoding="utf-8"))
    implemented = read_implemented(EVENT_RS)
    objects = {obj["handle"]: obj for obj in game["objects"]}
    frames = game["frames"]

    cond_used = Counter()
    act_used = Counter()
    cond_missing = Counter()
    act_missing = Counter()
    type_used = Counter()
    type_instances = Counter()

    audit_events = []
    frame_rows = []
    for index, frame in enumerate(frames):
        inst_count = len(frame.get("instances", []))
        event_count = len(frame.get("events", []))
        layers = len(frame.get("layers", []))
        frame_rows.append(
            (index, frame.get("name", ""), frame.get("width", 0), frame.get("height", 0),
             layers, inst_count, event_count)
        )
        audit_events.append(
            f"FRAME {index:03d} {frame.get('name', '')} "
            f"{frame.get('width', 0)}x{frame.get('height', 0)} "
            f"layers={layers} instances={inst_count} events={event_count}"
        )
        for inst in frame.get("instances", []):
            obj = objects.get(inst.get("object_info"))
            if obj:
                type_used[obj["object_type"]] += 1
                type_instances[obj["object_type"]] += 1
        for event_index, event in enumerate(frame.get("events", [])):
            cond_parts = []
            for cond in event.get("conditions", []):
                key = opcode_key(cond)
                cond_used[key] += 1
                if key not in implemented["CONDITIONS"]:
                    cond_missing[key] += 1
                oi = cond.get("object_info", 0)
                cond_parts.append(f"{key[0]},{key[1]} oi={oi} {fmt_params(cond.get('params'))}")
            act_parts = []
            for act in event.get("actions", []):
                key = opcode_key(act)
                act_used[key] += 1
                if key not in implemented["ACTIONS"]:
                    act_missing[key] += 1
                oi = act.get("object_info", 0)
                act_parts.append(f"{key[0]},{key[1]} oi={oi} {fmt_params(act.get('params'))}")
            audit_events.append(
                f"  E{event_index:03d} C: " + " | ".join(cond_parts) +
                "  A: " + " | ".join(act_parts)
            )
        audit_events.append("")

    lines = []
    lines.append("# Game data audit")
    lines.append("")
    lines.append(f"Source: `{args.game}`")
    lines.append("")
    lines.append("## Totals")
    lines.append("")
    lines.append(f"- Frames: {len(frames)}")
    lines.append(f"- Objects: {len(objects)}")
    lines.append(f"- Images: {len(game.get('images', []))}")
    lines.append(f"- Sounds: {len(game.get('sounds', []))}")
    lines.append(f"- Conditions used: {sum(cond_used.values())} ({len(cond_used)} kinds)")
    lines.append(f"- Actions used: {sum(act_used.values())} ({len(act_used)} kinds)")
    lines.append("")
    lines.append("### Objects by type")
    lines.append("")
    type_count = Counter(obj["object_type"] for obj in objects.values())
    for obj_type, count in sorted(type_count.items()):
        name = OBJECT_TYPES.get(obj_type, f"Extension {obj_type - 32}")
        lines.append(f"- {obj_type} ({name}): {count} defined, {type_used[obj_type]} placed")
    lines.append("")
    lines.append("## Frames")
    lines.append("")
    lines.append("| # | Name | Size | Layers | Instances | Events |")
    lines.append("|---|------|------|--------|-----------|--------|")
    for row in frame_rows:
        lines.append(f"| {row[0]} | {row[1]} | {row[2]}x{row[3]} | {row[4]} | {row[5]} | {row[6]} |")
    lines.append("")
    lines.append("## Opcodes used but not declared implemented")
    lines.append("")
    lines.append("These counts come from the opcode tables in `event.rs`. A separate")
    lines.append("match arm can still implement an opcode, so check the code before")
    lines.append("you change it.")
    lines.append("")
    lines.append("### Conditions")
    lines.append("")
    if cond_missing:
        lines.append("| Object type | Opcode | Uses |")
        lines.append("|---|---|---|")
        for (obj_type, num), count in cond_missing.most_common():
            lines.append(f"| {obj_type} | {num} | {count} |")
    else:
        lines.append("None.")
    lines.append("")
    lines.append("### Actions")
    lines.append("")
    if act_missing:
        lines.append("| Object type | Opcode | Uses |")
        lines.append("|---|---|---|")
        for (obj_type, num), count in act_missing.most_common():
            lines.append(f"| {obj_type} | {num} | {count} |")
    else:
        lines.append("None.")
    lines.append("")

    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "audit.md").write_text("\n".join(lines), encoding="utf-8")
    (args.out / "audit_events.txt").write_text("\n".join(audit_events), encoding="utf-8")

    object_rows = ["handle\ttype\tflags\tname\tanimations\tbackdrop"]
    image_rows = ["image\tobjects"]
    image_owners = {}
    for obj in sorted(objects.values(), key=lambda item: item["handle"]):
        anim = []
        for animation in obj.get("animations", []):
            for direction in animation.get("directions", []):
                frames = direction.get("frames", [])
                if frames:
                    anim.append(f"{animation['index']}:" + ",".join(str(f) for f in frames))
                    for image in frames:
                        image_owners.setdefault(image, []).append(obj["handle"])
        bd = obj.get("backdrop")
        object_rows.append(
            f"{obj['handle']}\t{obj['object_type']}\t{obj.get('flags', 0)}\t"
            f"{obj['name']}\t" + ";".join(anim) + "\t" + (str(bd) if bd else "")
        )
    for image in sorted(image_owners):
        owners = ",".join(str(h) for h in sorted(set(image_owners[image])))
        image_rows.append(f"{image}\t{owners}")
    (args.out / "audit_objects.tsv").write_text("\n".join(object_rows), encoding="utf-8")
    (args.out / "audit_images.tsv").write_text("\n".join(image_rows), encoding="utf-8")
    print(f"wrote {args.out / 'audit.md'}")
    print(f"wrote {args.out / 'audit_events.txt'}")
    print(f"wrote {args.out / 'audit_objects.tsv'}")
    print(f"wrote {args.out / 'audit_images.tsv'}")


if __name__ == "__main__":
    main()
