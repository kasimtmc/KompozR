#!/usr/bin/env python3
"""The native layer check's screenshot (stage 17 V7; CI's): the screen as the compositor shows it, with the
showcase's `KOMPOZ_MEDIA_CHECK=native` window on it — the video's colour bars there (only the native layer under the
window draws them: the window leaves a hole) and the app's green controls bar (drawn by KompozR over the layer);
with --blended, the app's translucent white band over the picture blended with the bars (each bar's colour halfway to
white: the layer under the content, as on Wayland, the web, macOS and Windows — not X11's child window over it).
Counts the pixels of each (a PNG read with the standard library: 8-bit RGB or RGBA, not interlaced); fails if any is
missing. Usage: check-native-layer.py [--blended] <screenshot.png>"""

import struct
import sys
import zlib


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{path}: not a PNG")
    pos, idat, width = 8, b"", 0
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        kind = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, color, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or color not in (2, 6) or interlace:
                raise SystemExit(f"{path}: depth {depth}, color type {color}, interlace {interlace}: not read here")
            channels = 3 if color == 2 else 4
        elif kind == b"IDAT":
            idat += body
    raw = zlib.decompress(idat)
    stride = width * channels
    rows, prev = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b = prev[i]
            c = prev[i - channels] if i >= channels else 0
            if kind == 1:
                line[i] = (line[i] + a) & 255
            elif kind == 2:
                line[i] = (line[i] + b) & 255
            elif kind == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line)
        prev = line
    return width, height, channels, rows


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    blended = "--blended" in sys.argv[1:]
    width, height, channels, rows = read_png(args[0])
    # (the controls are KompozR's exact green; the bars the decoder's, near their colours; the band's blend half white
    # over them)
    near = lambda px, want, slack: all(abs(px[i] - want[i]) <= slack for i in range(3))
    wanted = {
        "controls (0,192,0)": ((0, 192, 0), 25),
        "yellow bar": ((255, 255, 0), 80),
        "cyan bar": ((0, 255, 255), 80),
        "magenta bar": ((255, 0, 255), 80),
        "black": ((0, 0, 0), 25),
    }
    if blended:
        wanted.update({
            "yellow bar under the band": ((255, 255, 128), 40),
            "cyan bar under the band": ((128, 255, 255), 40),
            "magenta bar under the band": ((255, 128, 255), 40),
        })
    counts = {name: 0 for name in wanted}
    for line in rows:
        for x in range(width):
            px = line[x * channels:x * channels + 3]
            for name, (want, slack) in wanted.items():
                if near(px, want, slack):
                    counts[name] += 1
    print(f"{args[0]}: {width}x{height}: {counts}")
    missing = [name for name, n in counts.items() if n < 500 and name != "black"]
    if missing:
        raise SystemExit(f"not on the screen: {', '.join(missing)}")


main()
