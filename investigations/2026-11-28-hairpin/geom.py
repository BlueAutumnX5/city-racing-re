r"""geom.py - READ ONLY (2026-11-28): where do the stock AI aim lines cut the inside of a bend, on the player's world?

Route points are the AI road cells (kind 3, 4 m grid, centre at +4).  The shipped brains steer at one point:
  racer   0x0043ea60: route[target + L], L = min(4 or 3, speed term)  (3 on cells whose byte +0x22 is 0, else 4)
  traffic 0x0043c660: route[target + 1]
`target` moves on once the car is within ~one car width (+0x8b4) of it, so a car aims from about route[target].
For every cell with 2 links and each way along its chain: the chord route[k] -> route[k + m] for m = 1..4 and the
greatest distance of the points between from it (the 'cut' = how far the straight aim line passes inside the road).
Prints the worst places (clustered 30 m) and a whole-map count.   USAGE  py geom.py [Data folder]"""
import collections
import math
import os
import struct
import sys

S, REC = 600, 48
NAME = "Data/Landscape/GlobalRoute.dat"
RE_DATA = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"


def find(hdr, name):
    want = name.lower().encode()
    i = 0
    while i < len(hdr):
        end = hdr.index(b"\0", i)
        size, off = struct.unpack_from("<II", hdr, end + 1)
        got = bytes(c ^ 0x80 for c in hdr[i:end]).lower().replace(b"\\", b"/")
        if got == want:
            return size, off
        i = end + 9
    return None


def entry(folder, name):
    hdr = open(os.path.join(folder, "World.hdr"), "rb").read()
    size, off = find(hdr, name)
    with open(os.path.join(folder, "World.pak"), "rb") as f:
        f.seek(off)
        return f.read(size)


def graph(folder):
    b = entry(folder, NAME)
    road = [i for i in range(S * S) if b[i * REC] == 3]
    pts = {i: struct.unpack_from("<3f", b, i * REC + 4) for i in road}
    votes = collections.Counter()
    for i in road[:4000]:
        for s in range(min(b[i * REC + 0x20], 4)):
            p = struct.unpack_from("<I", b, i * REC + 0x10 + 4 * s)[0]
            for j in (i - 601, i - 600, i - 599, i - 1, i + 1, i + 599, i + 600, i + 601):
                votes[p - j * REC] += 1
    base = votes.most_common(1)[0][0]
    links = collections.defaultdict(set)
    for i in road:
        for s in range(min(b[i * REC + 0x20], 4)):
            p = struct.unpack_from("<I", b, i * REC + 0x10 + 4 * s)[0]
            d = p - base
            if d % REC or not 0 <= d // REC < S * S or b[d // REC * REC] != 3:
                continue
            links[i].add(d // REC)
            links[d // REC].add(i)
    return b, road, pts, links


def seg_dist(p, a, c):
    dx, dz = c[0] - a[0], c[1] - a[1]
    l2 = dx * dx + dz * dz
    t = 0.0 if l2 < 1e-9 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2))
    return math.hypot(p[0] - a[0] - dx * t, p[1] - a[1] - dz * t)


def turn(a, b, c):
    h1 = math.atan2(b[0] - a[0], b[1] - a[1])
    h2 = math.atan2(c[0] - b[0], c[1] - b[1])
    return (h2 - h1 + math.pi) % (2 * math.pi) - math.pi


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else RE_DATA
    b, road, pts, links = graph(folder)
    xz = {i: (p[0], p[2]) for i, p in pts.items()}
    rows = []
    for c in road:
        if len(links[c]) != 2:
            continue
        for first in links[c]:
            ch = [c, first]
            while len(ch) < 6:
                nx = [j for j in links[ch[-1]] if j != ch[-2]]
                if len(nx) != 1:
                    break
                ch.append(nx[0])
            if len(ch) < 6:
                continue
            P = [xz[i] for i in ch]
            cuts = [max([seg_dist(P[j], P[0], P[m]) for j in range(1, m)] or [0.0]) for m in range(1, 5)]
            tot = sum(turn(P[j - 1], P[j], P[j + 1]) for j in range(1, 5))
            L = 3 if b[c * REC + 0x22] == 0 else 4
            rows.append((cuts[L - 1], cuts, math.degrees(abs(tot)), L, P[0], pts[c][1]))
    print(f"{folder}: {len(road)} road cells, {len(rows)} (cell, way) samples with 5 points ahead")
    for lim in (1.0, 2.0, 3.0, 4.0, 6.0):
        n = sum(1 for r in rows if r[0] > lim)
        print(f"  racer aim (stock L) cuts > {lim:3.1f} m: {n:5}   traffic aim (1 ahead, m=2 from 1 before) cuts > "
              f"{lim:3.1f} m: {sum(1 for r in rows if r[1][1] > lim):5}")
    rows.sort(key=lambda r: -r[0])
    seen = []
    print("\nworst places (one per 30 m):  x z y | L | turn over 4 segs | cut m=1..4")
    for cut, cuts, tot, L, p, y in rows:
        if any(math.dist(p, q) < 30 for q in seen):
            continue
        seen.append(p)
        print(f"  ({p[0]:8.1f},{p[1]:8.1f}) y {y:6.1f} | L {L} | {tot:5.0f} deg | "
              + "  ".join(f"{x:4.1f}" for x in cuts))
        if len(seen) >= 30:
            break
    return 0


if __name__ == "__main__":
    sys.exit(main())
