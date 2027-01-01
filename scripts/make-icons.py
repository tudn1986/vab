#!/usr/bin/env python3
"""Biểu tượng VAB (24/12/2026): 6 mẫu, mỗi mẫu một tệp SVG (thẻ trình duyệt, màn hình khởi động) và một tệp ICO
(Windows: biểu tượng của VAB.exe và lối tắt). Chỉ dùng thư viện chuẩn của Python.

    python3 scripts/make-icons.py            # ghi apps/vab-server/icons/vab-1..6.svg và .ico, web/public/favicon.svg
    python3 scripts/make-icons.py --preview xem.png

Hình vẽ là các đa giác (chữ V, A, B cũng vậy) nên SVG và ICO giống nhau tới từng điểm.
"""
import math
import struct
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "apps" / "vab-server" / "icons"
SIZES = [16, 24, 32, 48, 64, 128, 256]
C = 512  # khung vẽ 512 x 512

def arc(cx, cy, r, a0, a1, n=24):
    return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)),
             cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]

def rrect(x0, y0, x1, y1, r):
    return (arc(x1 - r, y0 + r, r, -90, 0, 8) + arc(x1 - r, y1 - r, r, 0, 90, 8)
            + arc(x0 + r, y1 - r, r, 90, 180, 8) + arc(x0 + r, y0 + r, r, 180, 270, 8))

def circle(cx, cy, r, n=72):
    return arc(cx, cy, r, 0, 360, n)[:-1]

def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]

GLYPHS = {
    "V": (100, [[(0, 0), (22, 0), (50, 74), (78, 0), (100, 0), (61, 100), (39, 100)]]),
    "A": (100, [[(39, 0), (61, 0), (100, 100), (78, 100), (70, 78), (30, 78), (22, 100), (0, 100)],
                [(36, 60), (64, 60), (50, 24)]]),
    "B": (75, [[(0, 0)] + arc(45, 25, 25, -90, 90) + arc(50, 75, 25, -90, 90) + [(0, 100)],
               [(18, 18)] + arc(45, 25, 7, -90, 90, 12) + [(18, 32)],
               [(18, 68)] + arc(50, 75, 7, -90, 90, 12) + [(18, 82)]]),
}

def text(s, cx, cy, height, gap=7):
    k = height / 100
    widths = [GLYPHS[ch][0] for ch in s]
    total = (sum(widths) + gap * (len(s) - 1)) * k
    x = cx - total / 2
    polys = []
    for ch in s:
        w, ps = GLYPHS[ch]
        polys += [[(x + px * k, cy - height / 2 + py * k) for px, py in p] for p in ps]
        x += (w + gap) * k
    return polys

def tile(color):
    return (color, [rrect(16, 16, 496, 496, 104)])

def designs():
    white, d = "#FFFFFF", []
    d.append(("Xanh VAB", [tile("#1F4E9C"), (white, text("VAB", 256, 238, 132)),
                           (white, [rrect(118, 344, 394, 364, 10)])]))
    d.append(("Sổ cái", [tile("#0F7B5C"), (white, [rrect(126, 96, 386, 416, 26)]),
                         ("#0F7B5C", [rect(160, 96, 176, 416)]),
                         ("#0F7B5C", text("VAB", 286, 196, 64, 8)),
                         ("#7FC4AE", [rect(206, 268, 352, 280), rect(206, 310, 352, 322), rect(206, 352, 322, 364)])]))
    d.append(("Biểu đồ", [tile("#0E7490"), (white, text("VAB", 256, 132, 76)),
                          (white, [rrect(120, 300, 190, 400, 10), rrect(221, 248, 291, 400, 10), rrect(322, 196, 392, 400, 10)]),
                          ("#A5F3FC", [rect(104, 412, 408, 424)])]))
    d.append(("Đồng xu", [tile("#B45309"), ("#FDE68A", [circle(256, 256, 176)]),
                          ("#B45309", [circle(256, 256, 150), circle(256, 256, 138)]),
                          ("#B45309", text("V", 256, 258, 150))]))
    beads = []
    for row, xs in ((176, (150, 196, 316)), (256, (150, 270, 316, 362)), (336, (196, 242, 362))):
        beads += [circle(x, row, 20, 40) for x in xs]
    d.append(("Bàn tính", [tile("#334155"), (white, [rrect(104, 112, 408, 400, 22), rrect(124, 132, 388, 380, 10)]),
                           ("#CBD5E1", [rect(124, 172, 388, 180), rect(124, 252, 388, 260), rect(124, 332, 388, 340)]),
                           ("#F59E0B", beads)]))
    d.append(("Con dấu", [tile("#9F1239"), (white, [circle(256, 256, 178), circle(256, 256, 156)]),
                          (white, text("VAB", 256, 256, 96, 8))]))
    return d

def svg(layers):
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {C} {C}">']
    for color, polys in layers:
        dpath = " ".join("M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in p) + " Z" for p in polys)
        out.append(f'<path fill="{color}" fill-rule="evenodd" d="{dpath}"/>')
    out.append("</svg>\n")
    return "\n".join(out)

def coverage(polys, size, ss):
    """Tỉ lệ phủ của mỗi điểm ảnh (luật chẵn lẻ), lấy mẫu ss x ss trong mỗi điểm ảnh."""
    w = size * ss
    k = w / C
    edges = []
    for p in polys:
        for i in range(len(p)):
            (x0, y0), (x1, y1) = p[i], p[(i + 1) % len(p)]
            if y0 != y1:
                edges.append((x0 * k, y0 * k, x1 * k, y1 * k))
    cov = [0] * (size * size)
    for sy in range(w):
        y = sy + 0.5
        xs = sorted(x0 + (y - y0) * (x1 - x0) / (y1 - y0) for x0, y0, x1, y1 in edges
                    if (y0 <= y < y1) or (y1 <= y < y0))
        base = (sy // ss) * size
        for i in range(0, len(xs) - 1, 2):
            s0 = max(0, math.ceil(xs[i] - 0.5))
            s1 = min(w - 1, math.ceil(xs[i + 1] - 0.5) - 1)
            if s1 < s0:
                continue
            p0, p1 = s0 // ss, s1 // ss
            if p0 == p1:
                cov[base + p0] += s1 - s0 + 1
            else:
                cov[base + p0] += ss - s0 % ss
                for px in range(p0 + 1, p1):
                    cov[base + px] += ss
                cov[base + p1] += s1 % ss + 1
    n = ss * ss
    return [c / n for c in cov]

def render(layers, size):
    ss = 8 if size <= 32 else 4
    px = [[0.0, 0.0, 0.0, 0.0] for _ in range(size * size)]  # nhân sẵn alpha
    for color, polys in layers:
        r, g, b = (int(color[i:i + 2], 16) / 255 for i in (1, 3, 5))
        for i, a in enumerate(coverage(polys, size, ss)):
            if a:
                p = px[i]
                p[0] = r * a + p[0] * (1 - a)
                p[1] = g * a + p[1] * (1 - a)
                p[2] = b * a + p[2] * (1 - a)
                p[3] = a + p[3] * (1 - a)
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            r, g, b, a = px[y * size + x]
            if a > 0:
                r, g, b = r / a, g / a, b / a
            row += bytes(min(255, round(v * 255)) for v in (r, g, b, a))
        rows.append(bytes(row))
    return size, b"".join(rows)

def chunk(t, data):
    return struct.pack(">I", len(data)) + t + data + struct.pack(">I", zlib.crc32(t + data) & 0xFFFFFFFF)

def png(size, raw, height=None):
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, height or size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))

def ico(pngs):
    head = struct.pack("<HHH", 0, 1, len(pngs))
    offset = 6 + 16 * len(pngs)
    entries, data = b"", b""
    for size, blob in pngs:
        s = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", s, s, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    return head + entries + data

def main():
    ds = designs()
    if len(sys.argv) == 3 and sys.argv[1] == "--preview":
        size = 128
        imgs = [render(layers, size)[1] for _, layers in ds] + [render(layers, 32)[1] for _, layers in ds]
        w = size * len(ds)
        rows = []
        for y in range(size):
            row = bytearray([0])
            for raw in imgs[:len(ds)]:
                row += raw[y * (size * 4 + 1) + 1:(y + 1) * (size * 4 + 1)]
            rows.append(bytes(row))
        for y in range(32):
            row = bytearray([0])
            for raw in imgs[len(ds):]:
                row += raw[y * (32 * 4 + 1) + 1:(y + 1) * (32 * 4 + 1)] + bytes((size - 32) * 4)
            rows.append(bytes(row))
        out = png(w, b"".join(rows), size + 32)
        Path(sys.argv[2]).write_bytes(out)
        return
    OUT.mkdir(parents=True, exist_ok=True)
    for n, (name, layers) in enumerate(ds, 1):
        (OUT / f"vab-{n}.svg").write_text(svg(layers), encoding="utf-8")
        (OUT / f"vab-{n}.ico").write_bytes(ico([(s, png(*render(layers, s))) for s in SIZES]))
        print(f"vab-{n}: {name}")
    (ROOT / "web" / "public" / "favicon.svg").write_text(svg(ds[0][1]), encoding="utf-8")

if __name__ == "__main__":
    main()
