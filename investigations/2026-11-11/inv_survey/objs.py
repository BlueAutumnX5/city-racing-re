"""object lists + custom bridge geometry (port of bridge.rs layout/marks/deck)"""
import math, struct
from common import *

SLOTS, VERTS_AT, TRIS_AT, BOUNDS_AT, BOUNDS, VERTEX, COUNTS, POINT = 16, 0x40, 0x80, 0xC0, 40, 32, 64, 12


def parse_list(text):
    out = []
    lines = text.splitlines()
    for k, l in enumerate(lines):
        if l.startswith("Object file name:"):
            name = l[32:].strip()
            p = lines[k + 1][32:]
            o = lines[k + 2][32:]
            P = [float(p[0:8]), float(p[9:17]), float(p[18:])]
            O = [float(o[0:8]), float(o[9:17]), float(o[18:])]
            out.append((name, P, O))
    return out


def lists(data):
    m = pmap(data, "Objects")
    res = {}
    for n, b in m.items():
        if n.lower().endswith("/staticobjects.obj"):
            res[n.split("/")[-2]] = parse_list(crpak.xor80(b).decode("latin-1"))
    return res, m


def u(b, o):
    return struct.unpack_from("<I", b, o)[0]


def fl(b, o):
    return struct.unpack_from("<f", b, o)[0]


def layout(b):
    used = [i for i in range(SLOTS) if u(b, VERTS_AT + i * 4)]
    o = BOUNDS_AT + len(used) * BOUNDS
    slots = []
    for i in used:
        nv, nt = u(b, VERTS_AT + i * 4), u(b, TRIS_AT + i * 4)
        at = o; o += nv * VERTEX; ix = o; o += nt * 6
        slots.append((i, at, nv, ix, nt))
    return slots, o


def marks(b, table, kind):
    o = table + COUNTS
    for k in range(kind):
        o += u(b, table + k * 4) * POINT
    return [struct.unpack_from("<3f", b, o + i * POINT) for i in range(u(b, table + kind * 4))]


def floors(b, slots, x, z, out, only=None):
    for (slot, at, nv, ix, nt) in slots:
        if only is not None and slot != only:
            continue
        P = [struct.unpack_from("<3f", b, at + i * VERTEX) for i in range(nv)]
        for t in range(nt):
            ia, ic, ie = struct.unpack_from("<3H", b, ix + t * 6)
            a, c, e = P[min(ia, nv - 1)], P[min(ic, nv - 1)], P[min(ie, nv - 1)]
            d = (c[2] - e[2]) * (a[0] - e[0]) + (e[0] - c[0]) * (a[2] - e[2])
            if abs(d) < 1e-6:
                continue
            v0 = ((c[2] - e[2]) * (x - e[0]) + (e[0] - c[0]) * (z - e[2])) / d
            v1 = ((e[2] - a[2]) * (x - e[0]) + (a[0] - e[0]) * (z - e[2])) / d
            v2 = 1 - v0 - v1
            if v0 < -1e-4 or v1 < -1e-4 or v2 < -1e-4:
                continue
            ux, uy, uz = c[0] - a[0], c[1] - a[1], c[2] - a[2]
            wx, wy, wz = e[0] - a[0], e[1] - a[1], e[2] - a[2]
            n = (uy * wz - uz * wy, uz * wx - ux * wz, ux * wy - uy * wx)
            ln = math.sqrt(sum(q * q for q in n)) or 1e-6
            if abs(n[1]) / ln >= 0.75:
                out.append(v0 * a[1] + v1 * c[1] + v2 * e[1])


def deck(b):
    slots, table = layout(b)
    m = marks(b, table, 8)
    z0 = min(p[2] for p in m); z1 = max(p[2] for p in m); half = max(abs(p[0]) for p in m)
    n = max(math.ceil((z1 - z0) / 2.0), 2)
    dz = (z1 - z0) / n
    ys = []; last = 0.0
    # pre-extract triangles once for speed
    tris = []
    for (slot, at, nv, ix, nt) in slots:
        P = [struct.unpack_from("<3f", b, at + i * VERTEX) for i in range(nv)]
        for t in range(nt):
            ia, ic, ie = struct.unpack_from("<3H", b, ix + t * 6)
            tris.append((P[min(ia, nv - 1)], P[min(ic, nv - 1)], P[min(ie, nv - 1)]))
    def hits_at(x, z):
        out = []
        for a, c, e in tris:
            if not (min(a[2], c[2], e[2]) - 1e-3 <= z <= max(a[2], c[2], e[2]) + 1e-3):
                continue
            d = (c[2] - e[2]) * (a[0] - e[0]) + (e[0] - c[0]) * (a[2] - e[2])
            if abs(d) < 1e-6:
                continue
            v0 = ((c[2] - e[2]) * (x - e[0]) + (e[0] - c[0]) * (z - e[2])) / d
            v1 = ((e[2] - a[2]) * (x - e[0]) + (a[0] - e[0]) * (z - e[2])) / d
            v2 = 1 - v0 - v1
            if v0 < -1e-4 or v1 < -1e-4 or v2 < -1e-4:
                continue
            ux, uy, uz = c[0] - a[0], c[1] - a[1], c[2] - a[2]
            wx, wy, wz = e[0] - a[0], e[1] - a[1], e[2] - a[2]
            nn = (uy * wz - uz * wy, uz * wx - ux * wz, ux * wy - uy * wx)
            ln = math.sqrt(sum(q * q for q in nn)) or 1e-6
            if abs(nn[1]) / ln >= 0.75:
                out.append(v0 * a[1] + v1 * c[1] + v2 * e[1])
        return out
    for i in range(n + 1):
        z = min(max(z0 + dz * i, z0 + 0.02), z1 - 0.02)
        h = hits_at(0.0, z) + hits_at(1.0, z)
        reach = 0.5 * dz + 0.3
        ok = [q for q in h if abs(q - last) <= reach]
        if ok:
            last = max(ok)
        ys.append(last)
    return dict(z0=z0, z1=z1, half=half, y=ys, slots=[(s[0], s[2], s[4]) for s in slots], marks=m)


def deck_at(d, z):
    y = d["y"]
    t = min(max((z - d["z0"]) / (d["z1"] - d["z0"]), 0), 1) * (len(y) - 1)
    i = min(int(t), len(y) - 2); w = t - i
    return y[i] * (1 - w) + y[i + 1] * w


def frame(P, O):
    f = [O[k] - P[k] for k in range(3)]
    ln = math.sqrt(sum(q * q for q in f)); f = [q / ln for q in f]
    up = [0, 1, 0]
    dt = f[1]
    up = [up[k] - dt * f[k] for k in range(3)]
    ln = math.sqrt(sum(q * q for q in up)); up = [q / ln for q in up]
    r = [up[1] * f[2] - up[2] * f[1], up[2] * f[0] - up[0] * f[2], up[0] * f[1] - up[1] * f[0]]
    return r, up, f


def to_world(fr, P, l):
    r, up, f = fr
    return [P[k] + r[k] * l[0] + up[k] * l[1] + f[k] * l[2] for k in range(3)]
