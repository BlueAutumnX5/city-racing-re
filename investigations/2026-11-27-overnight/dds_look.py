r"""dds_look.py <file.dds> - READ ONLY: decode mip 0 of a DXT1/DXT5 .dds and print where along u (columns) and v (rows) it is white,
yellow or see-through (alpha), as a character map; also writes a .png beside it to look at."""
import os
import struct
import sys
import zlib

b = open(sys.argv[1], "rb").read()
h, w = struct.unpack_from("<II", b, 12)
fourcc = b[84:88]
print("size", w, "x", h, "format", fourcc)


def c565(c):
    return (((c >> 11) & 31) * 255 // 31, ((c >> 5) & 63) * 255 // 63, (c & 31) * 255 // 31)


px = [[(0, 0, 0, 0)] * w for _ in range(h)]
o = 128
for by in range(h // 4):
    for bx in range(w // 4):
        if fourcc == b"DXT5":
            a0, a1 = b[o], b[o + 1]
            bits = int.from_bytes(b[o + 2:o + 8], "little")
            al = [a0, a1] + ([((6 - i) * a0 + (i + 1) * a1) // 7 for i in range(6)] if a0 > a1 else [((4 - i) * a0 + (i + 1) * a1) // 5 for i in range(4)] + [0, 255])
            o += 8
        elif fourcc == b"DXT3":
            bits4 = int.from_bytes(b[o:o + 8], "little")
            al3 = [((bits4 >> (4 * i)) & 15) * 17 for i in range(16)]
            al = None
            o += 8
        else:
            al = None
            al3 = None
        c0, c1, idx = struct.unpack_from("<HHI", b, o)
        o += 8
        p0, p1 = c565(c0), c565(c1)
        if c0 > c1 or fourcc in (b"DXT5", b"DXT3"):
            cols = [p0, p1, tuple((2 * p0[k] + p1[k]) // 3 for k in range(3)), tuple((p0[k] + 2 * p1[k]) // 3 for k in range(3))]
        else:
            cols = [p0, p1, tuple((p0[k] + p1[k]) // 2 for k in range(3)), (0, 0, 0)]
        for i in range(16):
            x, y = bx * 4 + i % 4, by * 4 + i // 4
            col = cols[(idx >> (2 * i)) & 3]
            a = al[(bits >> (3 * i)) & 7] if al else (al3[i] if fourcc == b"DXT3" else 255)
            px[y][x] = (*col, a)


def ch(p):
    r, g, bl, a = p
    if a < 64:
        return "."
    if r > 200 and g > 200 and bl > 200:
        return "W"
    if r > 180 and g > 150 and bl < 120:
        return "Y"
    return "?"


print("rows = v (top = v 0), columns = u 0..1:")
for y in range(0, h, max(1, h // 32)):
    print(f"{y / h:5.2f} " + "".join(ch(px[y][x]) for x in range(0, w, max(1, w // 64))))
raw = b"".join(b"\x00" + bytes(c for p in row for c in p) for row in px)


def chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)


png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(os.path.splitext(sys.argv[1])[0] + ".png", "wb").write(png)
