r"""make_test_models.py <folder> - test models for the 3D import, written with the standard library only:
  signbox.obj + signbox.mtl + signbox.png   a 4 x 3 x 1 m box; its FRONT faces -Z (Blender's forward) and carries the picture:
                                            left half RED, right half BLUE, a white F (reads right only if not mirrored), a
                                            YELLOW bar along the top (top only if v is right); the other faces are red
  pyramid.obj                               3 x 3 base, 4 m high, no normals, no material (made normals + the asphalt fallback)"""
import os
import struct
import sys
import zlib

W = H = 256


def png(path, px):
    raw = b"".join(b"\x00" + bytes(c for p in row for c in p) for row in px)

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    open(path, "wb").write(data)


def picture():
    px = [[(200, 30, 30) if x < W // 2 else (30, 60, 200) for x in range(W)] for y in range(H)]
    for y in range(0, 28):
        for x in range(W):
            px[y][x] = (240, 220, 40)                          # yellow bar along the TOP (image row 0 = top)
    for y in range(60, 220):                                   # the F: a stem and two arms to the RIGHT
        for x in range(70, 100):
            px[y][x] = (255, 255, 255)
    for y in range(60, 90):
        for x in range(100, 190):
            px[y][x] = (255, 255, 255)
    for y in range(125, 150):
        for x in range(100, 165):
            px[y][x] = (255, 255, 255)
    return px


def signbox(folder):
    x0, x1, y0, y1, z0, z1 = -2.0, 2.0, 0.0, 3.0, -0.5, 0.5
    v = []
    vt = ["vt 0 0", "vt 1 0", "vt 1 1", "vt 0 1", "vt 0.05 0.3"]
    f = []

    def quad(a, b, c, d, n, front):
        base = len(v)
        v.extend([a, b, c, d])
        vn = n
        uv = [1, 2, 3, 4] if front else [5, 5, 5, 5]
        f.append((base, uv, vn))
    # counter-clockwise seen from OUTSIDE (right-handed .obj)
    quad((x1, y0, z0), (x0, y0, z0), (x0, y1, z0), (x1, y1, z0), 1, True)    # FRONT, normal -Z: viewer-left is +X
    quad((x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1), 2, False)   # back, +Z
    quad((x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0), 3, False)   # -X side
    quad((x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x1, y1, z1), 4, False)   # +X side
    quad((x0, y1, z0), (x0, y1, z1), (x1, y1, z1), (x1, y1, z0), 5, False)   # top
    quad((x0, y0, z1), (x0, y0, z0), (x1, y0, z0), (x1, y0, z1), 6, False)   # bottom
    normals = ["vn 0 0 -1", "vn 0 0 1", "vn -1 0 0", "vn 1 0 0", "vn 0 1 0", "vn 0 -1 0"]
    lines = ["# test sign box (Blender style: Y up, -Z forward)", "mtllib signbox.mtl", "o SignBox"]
    lines += [f"v {a} {b} {c}" for a, b, c in v] + vt + normals + ["usemtl Sign"]
    for base, uv, n in f:
        lines.append("f " + " ".join(f"{base + k + 1}/{uv[k]}/{n}" for k in range(4)))
    open(os.path.join(folder, "signbox.obj"), "w").write("\n".join(lines) + "\n")
    open(os.path.join(folder, "signbox.mtl"), "w").write("newmtl Sign\nKd 1 1 1\nmap_Kd signbox.png\n")
    png(os.path.join(folder, "signbox.png"), picture())


def pyramid(folder):
    lines = ["# test pyramid: no normals, no material", "v -1.5 0 -1.5", "v 1.5 0 -1.5", "v 1.5 0 1.5", "v -1.5 0 1.5", "v 0 4 0",
             # counter-clockwise seen from outside (checked: cross(b - a, c - a) points out of every face)
             "f 2 1 5", "f 3 2 5", "f 4 3 5", "f 1 4 5", "f 1 2 3 4"]
    open(os.path.join(folder, "pyramid.obj"), "w").write("\n".join(lines) + "\n")


if __name__ == "__main__":
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    signbox(out)
    pyramid(out)
    print("written to", out)
