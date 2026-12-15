#!/usr/bin/env python3
"""List the relocation addresses of an ELF, grouped by segment flags.

Writes to a read-only segment kill the program on hardware.

Usage: python scripts/reloc-report.py <file.elf> [...]
"""
import re
import subprocess
import sys

READELF = r"C:/devkitPro/devkitA64/bin/aarch64-none-elf-readelf"
NM = r"C:/devkitPro/devkitA64/bin/aarch64-none-elf-nm"


def segments(path):
    out = subprocess.run([READELF, "-l", "-W", path], capture_output=True, text=True).stdout
    segs = []
    for line in out.splitlines():
        m = re.match(r"\s*LOAD\s+0x[0-9a-f]+\s+(0x[0-9a-f]+)\s+0x[0-9a-f]+\s+0x[0-9a-f]+\s+(0x[0-9a-f]+)\s+([RWE ]+)", line)
        if m:
            segs.append((int(m.group(1), 16), int(m.group(1), 16) + int(m.group(2), 16), m.group(3).strip()))
    return segs


def reloc_addrs(path):
    out = subprocess.run([READELF, "-r", "-W", path], capture_output=True, text=True).stdout
    addrs = []
    for line in out.splitlines():
        m = re.match(r"\s*(?:[0-9a-f]+:)?\s*([0-9a-f]{16})\s+([0-9a-f]{16})\s", line)
        if m:
            addrs.append(int(m.group(2), 16))
    return addrs


def symbols(path):
    out = subprocess.run([NM, "-n", "-C", path], capture_output=True, text=True).stdout
    syms = []
    for line in out.splitlines():
        parts = line.split(None, 2)
        if len(parts) == 3:
            try:
                syms.append((int(parts[0], 16), parts[2]))
            except ValueError:
                pass
    syms.sort()
    return syms


for path in sys.argv[1:]:
    segs = segments(path)
    syms = symbols(path)
    counts = {}
    ro = []
    for a in reloc_addrs(path):
        tag = next((f for s, e, f in segs if s <= a < e), "?")
        counts[tag] = counts.get(tag, 0) + 1
        if tag in ("R", "RX", "R E"):
            ro.append(a)
    print(path, "segments", [(hex(s), hex(e), f) for s, e, f in segs])
    print("  relocations per segment:", counts)
    if ro:
        print("  in read-only segment:", len(ro))
        seen = set()
        for a in ro:
            name = "<none>"
            for addr, sym in syms:
                if addr > a:
                    break
                name = sym
            if name not in seen:
                seen.add(name)
                print("   ", hex(a), "near", name)
