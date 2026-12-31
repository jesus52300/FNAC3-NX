#!/usr/bin/env python3
"""Build nro/source/prompts_data.h from the Switch button prompt PNGs.

The prompt pack (Nintendo Switch/Default/*.png) is 8-bit indexed 64x64 art.
The NRO embeds one small RGBA8 atlas with the icons the game shows on screen
(about 160 KB) so it does not need romfs or extra files on the SD card.

Usage: python scripts/gen-prompts.py <prompt_dir> <out_header>
"""
import os
import struct
import sys
import zlib

ATLAS_W = 512
ATLAS_H = 80

# 5x7 bitmap font, only the letters the labels need.
FONT = {
    'A': ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    'B': ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
    'C': ["01111", "10000", "10000", "10000", "10000", "10000", "01111"],
    'E': ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    'I': ["11111", "00100", "00100", "00100", "00100", "00100", "11111"],
    'K': ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    'L': ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    'M': ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
    'N': ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
    'O': ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
    'P': ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
    'R': ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    'S': ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    'T': ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
    'U': ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
    'V': ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
    'X': ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
    'Y': ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
}
FONT_SCALE = 2
CHAR_W = 5 * FONT_SCALE
CHAR_H = 7 * FONT_SCALE
CHAR_GAP = 2


def decode_png(path):
    data = open(path, 'rb').read()
    pos = 8
    idat = b''
    plte = None
    trns = None
    w = h = bit_depth = color_type = None
    while pos < len(data):
        ln, typ = struct.unpack('>I4s', data[pos:pos + 8])
        chunk = data[pos + 8:pos + 8 + ln]
        pos += 12 + ln
        if typ == b'IHDR':
            w, h, bit_depth, color_type, _, _, _ = struct.unpack('>IIBBBBB', chunk)
        elif typ == b'PLTE':
            plte = [tuple(chunk[i:i + 3]) for i in range(0, len(chunk), 3)]
        elif typ == b'tRNS':
            trns = list(chunk)
        elif typ == b'IDAT':
            idat += chunk
        elif typ == b'IEND':
            break
    if color_type != 3 or bit_depth not in (1, 2, 4, 8):
        raise ValueError(f'{path}: expected indexed PNG')
    raw = zlib.decompress(idat)
    stride = (w * bit_depth + 7) // 8
    rows = []
    prev = bytearray(stride)
    p = 0
    for _ in range(h):
        f = raw[p]
        p += 1
        line = bytearray(raw[p:p + stride])
        p += stride
        for x in range(stride):
            a = line[x - 1] if x >= 1 else 0
            b = prev[x]
            c = prev[x - 1] if x >= 1 else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + ((a + b) // 2)) & 255
            elif f == 4:
                pa = abs(b - c)
                pb = abs(a - c)
                pc = abs(a + b - 2 * c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 255
        rows.append(line)
        prev = line
    pixels = []
    for row in rows:
        for x in range(w):
            if bit_depth == 8:
                idx = row[x]
            else:
                per_byte = 8 // bit_depth
                byte = row[x // per_byte]
                shift = 8 - bit_depth * (x % per_byte + 1)
                idx = (byte >> shift) & ((1 << bit_depth) - 1)
            r, g, b = plte[idx]
            alpha = trns[idx] if trns and idx < len(trns) else 255
            pixels.append((255, 255, 255, alpha))
    return w, h, pixels


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 1
    src_dir, out_path = sys.argv[1], sys.argv[2]
    atlas = bytearray(ATLAS_W * ATLAS_H * 4)
    rects = {}

    def put(x, y, r, g, b, a):
        if 0 <= x < ATLAS_W and 0 <= y < ATLAS_H:
            o = (y * ATLAS_W + x) * 4
            atlas[o:o + 4] = bytes((r, g, b, a))

    icons = [
        ('ICON_A', 'switch_button_a.png'),
        ('ICON_B', 'switch_button_b.png'),
        ('ICON_X', 'switch_button_x.png'),
        ('ICON_Y', 'switch_button_y.png'),
        ('ICON_STICK', 'switch_stick_l.png'),
        ('ICON_L', 'switch_button_l.png'),
        ('ICON_PLUS', 'switch_button_plus.png'),
        ('ICON_MINUS', 'switch_button_minus.png'),
    ]
    cell = 40
    for i, (name, fname) in enumerate(icons):
        w, h, px = decode_png(os.path.join(src_dir, fname))
        for y in range(cell):
            sy = min(h - 1, int((y + 0.5) * h / cell))
            for x in range(cell):
                sx = min(w - 1, int((x + 0.5) * w / cell))
                r, g, b, a = px[sy * w + sx]
                put(i * cell + x, y, r, g, b, a)
        rects[name] = (i * cell, 0, cell, cell)

    rows = [
        ['LBL_SELECT', 'LBL_MOVE', 'LBL_CONTINUE', 'LBL_INTERACT', 'LBL_EXIT', 'LBL_RUN'],
        ['LBL_TYPE', 'LBL_CLICK', 'LBL_BACK', 'LBL_SPACE'],
    ]
    text = {
        'LBL_SELECT': 'SELECT',
        'LBL_MOVE': 'MOVE',
        'LBL_CONTINUE': 'CONTINUE',
        'LBL_INTERACT': 'INTERACT',
        'LBL_EXIT': 'PANICK',
        'LBL_TYPE': 'TYPE',
        'LBL_CLICK': 'CLICK',
        'LBL_BACK': 'BACK',
        'LBL_SPACE': 'SPACE',
        'LBL_RUN': 'RUN',
    }
    for row_idx, names in enumerate(rows):
        x = 2
        y0 = 46 + row_idx * 16
        for name in names:
            word = text[name]
            start_x = x
            for ch in word:
                glyph = FONT.get(ch)
                if glyph is None:
                    x += CHAR_W + CHAR_GAP
                    continue
                for gy, line in enumerate(glyph):
                    for gx, bit in enumerate(line):
                        if bit == '1':
                            for sy in range(FONT_SCALE):
                                for sx in range(FONT_SCALE):
                                    put(x + gx * FONT_SCALE + sx, y0 + gy * FONT_SCALE + sy,
                                        255, 255, 255, 255)
                x += CHAR_W + CHAR_GAP
            w = x - start_x - CHAR_GAP
            rects[name] = (start_x, y0, w, CHAR_H)
            x += 10

    order = [n for n, _ in icons] + [n for row in rows for n in row]
    with open(out_path, 'w', encoding='utf-8', newline='\n') as f:
        f.write('// Generated by scripts/gen-prompts.py. Do not edit by hand.\n')
        f.write('#pragma once\n\n')
        f.write(f'#define PROMPT_ATLAS_W {ATLAS_W}\n')
        f.write(f'#define PROMPT_ATLAS_H {ATLAS_H}\n\n')
        f.write('enum PromptKind {\n')
        for i, name in enumerate(order):
            f.write(f'    PROMPT_{name} = {i},\n')
        f.write('    PROMPT_KIND_COUNT\n};\n\n')
        f.write('struct PromptRect { unsigned short x, y, w, h; };\n')
        f.write('static const PromptRect kPromptRects[PROMPT_KIND_COUNT] = {\n')
        for name in order:
            x, y, w, h = rects[name]
            f.write(f'    {{{x}, {y}, {w}, {h}}},\n')
        f.write('};\n\n')
        f.write('static const unsigned char kPromptAtlas[] = {\n')
        for i in range(0, len(atlas), 24):
            f.write('    ' + ','.join(str(b) for b in atlas[i:i + 24]) + ',\n')
        f.write('};\n')
    print(f'wrote {out_path}: atlas {ATLAS_W}x{ATLAS_H}, {len(atlas)} bytes')
    return 0


if __name__ == '__main__':
    sys.exit(main())
