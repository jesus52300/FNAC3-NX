#!/usr/bin/env python3
"""Check the relative relocations of an ELF file.

Every relocated word must hold a value that points inside the loaded image.
If it does not, the NRO loader writes a bad pointer and the program crashes.

Usage: python scripts/check-relocs.py <file.elf>
"""
import re
import subprocess
import sys

import os

READELF = "aarch64-none-elf-readelf"
for base in ("C:/devkitPro", "/c/devkitPro", os.environ.get("DEVKITPRO", "")):
    if not base:
        continue
    cand = os.path.join(base, "devkitA64", "bin", "aarch64-none-elf-readelf.exe")
    if os.path.exists(cand):
        READELF = cand
        break


def sections(path):
    out = subprocess.run([READELF, "-S", "-W", path], capture_output=True, text=True).stdout
    secs = {}
    for line in out.splitlines():
        m = re.match(r"\s*\[\s*\d+\]\s+(\S+)\s+(\S+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)", line)
        if m:
            secs[m.group(1)] = (int(m.group(3), 16), int(m.group(4), 16), int(m.group(5), 16))
    return secs


def load_segments(path):
    out = subprocess.run([READELF, "-l", "-W", path], capture_output=True, text=True).stdout
    segs = []
    for line in out.splitlines():
        m = re.match(r"\s*LOAD\s+(0x[0-9a-f]+)\s+(0x[0-9a-f]+)\s+0x[0-9a-f]+\s+(0x[0-9a-f]+)\s+(0x[0-9a-f]+)", line)
        if m:
            off, vaddr, filesz, memsz = (int(m.group(i), 16) for i in range(1, 5))
            segs.append((vaddr, vaddr + memsz, off, filesz))
    return segs


def main():
    path = sys.argv[1]
    secs = sections(path)
    segs = load_segments(path)
    data = open(path, "rb").read()
    print("segments:", [(hex(a), hex(b)) for a, b, _, _ in segs])

    out = subprocess.run([READELF, "-r", "-W", path], capture_output=True, text=True).stdout
    addrs = []
    for line in out.splitlines():
        m = re.match(r"\s*(?:[0-9a-f]+:)?\s*([0-9a-f]{16})\s+([0-9a-f]{16})\s", line)
        if m:
            addrs.append(int(m.group(2), 16))
        else:
            m = re.match(r"\s*([0-9a-f]{16})\s+", line)
            if m:
                addrs.append(int(m.group(1), 16))
    print("relocated words:", len(addrs))

    def file_offset(vaddr):
        for vstart, vend, off, filesz in segs:
            if vstart <= vaddr < vend:
                if vaddr - vstart < filesz:
                    return off + (vaddr - vstart), vstart, vend
                return None, vstart, vend
        return None, None, None

    bad = 0
    for a in addrs:
        off, vstart, vend = file_offset(a)
        if off is None:
            print("  no file data at", hex(a))
            bad += 1
            continue
        if off + 8 > len(data):
            print("  past end of file at", hex(a))
            bad += 1
            continue
        value = int.from_bytes(data[off:off + 8], "little")
        inside = 0 <= value < 0x2000000 and any(s <= value < e for s, e, _, _ in segs)
        if not inside:
            sec = next((n for n, (av, o, sz) in secs.items() if av <= a < av + sz), "?")
            print("  BAD", hex(a), "in", sec, "value", hex(value))
            bad += 1
    print("bad values:", bad)


if __name__ == "__main__":
    main()
