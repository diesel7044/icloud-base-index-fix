#!/bin/sh
# Draw a simple app icon (blue cloud with a white check mark) using system tools.
# Usage: scripts/mkicon.sh <output.icns>
set -eu
out=${1:?usage: mkicon.sh <output.icns>}
base=${out%.icns}
iconset="$base.iconset"
mkdir -p "$iconset"
TMPDIR="$(dirname "$out")"; export TMPDIR
python3 - "$iconset" <<'PY'
import os, struct, sys, zlib

def round_rect_cloud(x, y):
    # Rounded base, x 250..780, y 520..720, radius 100.
    cx = min(max(x, 350), 680)
    cy = 620
    return (x - cx) ** 2 + (y - cy) ** 2 <= 100 ** 2

def in_cloud(x, y):
    return (
        (x - 330) ** 2 + (y - 560) ** 2 <= 170 ** 2
        or (x - 512) ** 2 + (y - 430) ** 2 <= 195 ** 2
        or (x - 700) ** 2 + (y - 555) ** 2 <= 165 ** 2
        or round_rect_cloud(x, y)
    )

def seg_dist(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    t = ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)
    t = min(max(t, 0.0), 1.0)
    return ((px - (ax + t * dx)) ** 2 + (py - (ay + t * dy)) ** 2) ** 0.5

def in_check(x, y):
    return min(
        seg_dist(x, y, 385, 580, 480, 675),
        seg_dist(x, y, 480, 675, 665, 470),
    ) <= 34

def draw(W):
    S = W / 1024.0
    subs = (-0.25, 0.25) if W <= 128 else (0.0,)
    rows = []
    for y in range(W):
        row = bytearray([0])
        for x in range(W):
            rs = gs = bs = covered = 0
            for oy in subs:
                for ox in subs:
                    vx, vy = (x + 0.5 + ox) / S, (y + 0.5 + oy) / S
                    if not in_cloud(vx, vy):
                        continue
                    if in_check(vx, vy):
                        r, g, b = 255, 255, 255
                    else:
                        t = min(max((vy - 235) / 495.0, 0.0), 1.0)
                        r, g, b = int(36 + 18 * t), int(108 + 40 * t), int(214 + 28 * t)
                    rs += r; gs += g; bs += b; covered += 1
            if covered:
                n = len(subs) ** 2
                row.extend((rs // covered, gs // covered, bs // covered, 255 * covered // n))
            else:
                row.extend((0, 0, 0, 0))
        rows.append(bytes(row))
    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)
    png = b'\x89PNG\r\n\x1a\n'
    png += chunk(b'IHDR', struct.pack('>IIBBBBB', W, W, 8, 6, 0, 0, 0))
    png += chunk(b'IDAT', zlib.compress(b''.join(rows), 9))
    png += chunk(b'IEND', b'')
    return png

sizes = [
    ('icon_16x16.png', 16), ('icon_16x16@2x.png', 32),
    ('icon_32x32.png', 32), ('icon_32x32@2x.png', 64),
    ('icon_128x128.png', 128), ('icon_128x128@2x.png', 256),
    ('icon_256x256.png', 256), ('icon_256x256@2x.png', 512),
    ('icon_512x512.png', 512), ('icon_512x512@2x.png', 1024),
]
cache = {}
for name, size in sizes:
    if size not in cache:
        cache[size] = draw(size)
    with open(os.path.join(sys.argv[1], name), 'wb') as f:
        f.write(cache[size])
PY
/usr/bin/iconutil -c icns "$iconset" -o "$out"
