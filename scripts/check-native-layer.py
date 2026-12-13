#!/usr/bin/env python3
"""The native layer check's screenshot (stage 17 V7; CI's): the screen as the compositor shows it, with the
showcase's `KOMPOZ_MEDIA_CHECK=native` window on it — the video's colour bars there (only the native layer under the
window draws them: the window leaves a hole) and the app's green controls bar (drawn by KompozR over the layer);
with --blended, the app's translucent white band over the picture blended with the bars (each bar's colour halfway to
white: the layer under the content, as on Wayland, the web, macOS and Windows — not X11's child window over it).
Counts the pixels of each (a PNG read with the standard library: 8-bit RGB or RGBA, not interlaced); fails if any is
missing. (stage 18) With --layout <the showcase's log>, the pictures are where the check says it laid them out: its
"native layout:" line (window px) placed on the screen by the green controls bar found there, each surface's pixels
— across it, near the picture's top and a quarter down it — the bar of the clip's seven (white, yellow, cyan, green,
magenta, red, blue, each a seventh of the picture's width) the picture puts there: a picture letterboxed (black where
it should be), squeezed or not cut as its content scale says (another bar there) fails. (stage 18) With --quadrants
"r,g,b r,g,b r,g,b r,g,b" (and --layout) the clip is one of four flat quadrants instead (an HDR fixture of
kompoz-platform's tests/media, the check run with KOMPOZ_MEDIA_NATIVE_CLIP): each surface's quadrants, at the middle
of each quarter of the picture, are those colours (top left, top right, bottom left, bottom right) within 8 codes.
Usage: check-native-layer.py [--blended] [--layout <log> [--quadrants <colours>]] <screenshot.png>"""

import re
import struct
import sys
import zlib

# The clip's bars, left to right (100 % bars), and black.
BARS = [(255, 255, 255), (255, 255, 0), (0, 255, 255), (0, 255, 0), (255, 0, 255), (255, 0, 0), (0, 0, 255)]
BAR_NAMES = ["white", "yellow", "cyan", "green", "magenta", "red", "blue"]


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


def read_layout(log):
    """The rects of the showcase's "native layout:" line: name -> (x, y, w, h), window px."""
    for line in open(log, encoding="utf-8", errors="replace"):
        if "native layout:" in line:
            found = re.findall(r"(\S+) (-?\d+),(-?\d+),(\d+),(\d+)", line.split("native layout:", 1)[1])
            return {name: tuple(int(v) for v in rect) for name, *rect in found}
    raise SystemExit(f"{log}: no 'native layout:' line")


def check_layout(layout, width, channels, rows, quadrants=None):
    """Fails unless each surface shows the bars (or the quadrants) where its picture puts them (see the module's
    doc)."""
    pixel = lambda x, y: tuple(rows[y][x * channels:x * channels + 3])
    # (the controls: the longest run of their green on the screen, its first row; its length over theirs the scale
    # of the shot's pixels over the window's. Their green as near as the colours' count takes it: a screen shot in a
    # display's colour space — macOS's — moves it a little; the bars' green, 255, and black stay far)
    green = lambda px: px[0] <= 25 and abs(px[1] - 192) <= 25 and px[2] <= 25
    best = None
    for y, line in enumerate(rows):
        x = 0
        while x < width:
            if not green(pixel(x, y)):
                x += 1
                continue
            start = x
            while x < width and green(pixel(x, y)):
                x += 1
            if best is None or x - start > best[2]:
                best = (start, y, x - start)
    cx, cy, cw, _ = layout["controls"]
    if best is None or best[2] < 20 or cw <= 0:
        raise SystemExit(f"the controls ({cw} px wide) aren't on the screen")
    scale = best[2] / cw
    if not 0.9 <= scale <= 3.1:
        raise SystemExit(f"the controls are {best[2]} px wide on the screen, {cw} in the window: not them")
    left, top = best[0] - cx * scale, best[1] - cy * scale
    print(f"the window's 0,0 at {left:.0f},{top:.0f} on the screen, its px x{scale:.2f}")
    covered = [layout[n] for n in ("band", "controls") if n in layout]
    inside = lambda r, x, y, m=0: r[0] + m <= x < r[0] + r[2] - m and r[1] + m <= y < r[1] + r[3] - m
    wrong = []
    if quadrants is not None:
        for surface in ("fill", "crop"):
            box, picture = layout[surface], layout[surface + "-picture"]
            for q, want in enumerate(quadrants):
                x = picture[0] + (0.25 + 0.5 * (q % 2)) * picture[2]
                y = picture[1] + (0.25 + 0.5 * (q // 2)) * picture[3]
                if not inside(box, x, y, 3) or any(inside(r, x, y, -3) for r in covered):
                    wrong.append(f"{surface}: quadrant {q} at {x:.0f},{y:.0f} isn't to be seen")
                    continue
                px = pixel(round(left + x * scale), round(top + y * scale))
                print(f"{surface}: quadrant {q} at {x:.0f},{y:.0f}: {px}, want {want}")
                if any(abs(px[c] - want[c]) > 8 for c in range(3)):
                    wrong.append(f"{surface}: quadrant {q} at {x:.0f},{y:.0f} is {px}, want {want}")
        if wrong:
            raise SystemExit("the pictures aren't as they should be:\n  " + "\n  ".join(wrong))
        return
    for surface in ("fill", "crop"):
        box, picture = layout[surface], layout[surface + "-picture"]
        bar_w = picture[2] / 7
        checked = 0
        for down in (0.05, 0.25):
            y = picture[1] + down * picture[3]
            for i in range(24):
                x = box[0] + (i + 0.5) * box[2] / 24
                bar = (x - picture[0]) / bar_w
                if not 0 <= bar < 7 or not 0.2 <= bar % 1 <= 0.8 or not inside(box, x, y, 3):
                    continue
                if any(inside(r, x, y, -3) for r in covered):
                    continue
                sx, sy = round(left + x * scale), round(top + y * scale)
                if not (0 <= sx < width and 0 <= sy < len(rows)):
                    continue  # (off the screen: not seen)
                px = pixel(sx, sy)
                near = min(range(8), key=lambda k: sum((px[c] - (BARS + [(0, 0, 0)])[k][c]) ** 2 for c in range(3)))
                checked += 1
                if near != int(bar):
                    seen = (BAR_NAMES + ["black"])[near]
                    wrong.append(f"{surface}: {x:.0f},{y:.0f} {seen} {px}, the {BAR_NAMES[int(bar)]} bar wanted")
        print(f"{surface}: the surface at {box}, the picture at {picture}: {checked} pixels checked")
        if checked < 12:
            wrong.append(f"{surface}: only {checked} pixels to check")
    if wrong:
        raise SystemExit("the pictures aren't as laid out:\n  " + "\n  ".join(wrong))


def main():
    argv = sys.argv[1:]
    layout = None
    if "--layout" in argv:
        at = argv.index("--layout")
        layout = read_layout(argv[at + 1])
        del argv[at:at + 2]
    quadrants = None
    if "--quadrants" in argv:
        at = argv.index("--quadrants")
        quadrants = [tuple(int(v) for v in c.split(",")) for c in argv[at + 1].split()]
        del argv[at:at + 2]
        if layout is None or len(quadrants) != 4 or any(len(c) != 3 for c in quadrants):
            raise SystemExit("--quadrants needs --layout and four r,g,b colours")
    args = [a for a in argv if not a.startswith("--")]
    blended = "--blended" in argv
    width, height, channels, rows = read_png(args[0])
    if layout is not None:
        check_layout(layout, width, channels, rows, quadrants)
    if quadrants is not None:
        return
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
