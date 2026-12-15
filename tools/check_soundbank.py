"""Check the sounds.fnac index with the same rules as nro/source/audio.cpp.

Usage: python tools/check_soundbank.py work/sounds.fnac
"""

import struct
import sys


def main():
    data = open(sys.argv[1], "rb").read()
    if data[:8] != b"FNACSND1":
        print("bad magic")
        return 1
    count = struct.unpack_from("<I", data, 8)[0]
    p = 12
    handles = []
    total = 0
    ogg = 0
    for i in range(count):
        handle = struct.unpack_from("<I", data, p)[0]
        p += 4
        name_len = struct.unpack_from("<I", data, p)[0]
        p += 4
        name = data[p:p + name_len].decode("utf-8", "replace")
        p += name_len
        data_len = struct.unpack_from("<I", data, p)[0]
        p += 4
        if data[p:p + 4] != b"OggS":
            print(f"entry {i} ({name}) is not Ogg data")
            return 1
        ogg += 1
        p += data_len
        handles.append(handle)
        total += 1
    if p != len(data):
        print(f"index ends at {p}, file is {len(data)} bytes")
        return 1
    print(f"entries {total}, ogg files {ogg}, bytes {len(data)}")
    print(f"handles {min(handles)}..{max(handles)}, unique {len(set(handles))}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
