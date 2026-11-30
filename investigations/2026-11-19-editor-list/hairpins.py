r"""hairpins.py - READ ONLY (2026-11-19): where can the game's pathfinder take a SHORTCUT between two road legs?

The stock A* 0x0042d260 (race courses, spawn routes) steps between TOUCHING traffic cells (kind 3, the 3 x 3 block), even
where no saved link joins them; `linkpath` only refuses a step over 10 m up / down. At a hairpin or on a zig-zag the
two legs' centre cells can touch while the road between them is long: a race course then runs straight across.

For every pair of touching kind-3 cells that are NOT linked, this measures how far apart they are ALONG the links
(breadth-first, up to 40 hops). Far along the road but touching = a shortcut. Prints clusters with the height step.
USAGE  py hairpins.py [World.pak folder ...]   (default: the RE install and the Editor copy)"""
import collections
import os
import struct
import sys

N, REC = 600, 48
DISK_BASE = 0x01967A20
NAME = "Data/Landscape/GlobalRoute.dat"
DEFAULT = [r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data", r"D:\Projects Overflow\City Racing Editor\Data"]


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


def routes(folder):
    hdr = open(os.path.join(folder, "World.hdr"), "rb").read()
    size, off = find(hdr, NAME)
    with open(os.path.join(folder, "World.pak"), "rb") as f:
        f.seek(off)
        return f.read(size)


def analyse(folder):
    b = routes(folder)
    kind = b[0::REC]
    road = [i for i in range(N * N) if kind[i] == 3]
    pts = {i: struct.unpack_from("<3f", b, i * REC + 4) for i in road}
    # the link base: the file may hold disk-base or live pointers (keeplinks accepts both)
    votes = collections.Counter()
    for i in road[:4000]:
        deg = min(b[i * REC + 0x20], 4)
        for s in range(deg):
            p = struct.unpack_from("<I", b, i * REC + 0x10 + 4 * s)[0]
            for j in (i - 601, i - 600, i - 599, i - 1, i + 1, i + 599, i + 600, i + 601):
                votes[p - j * REC] += 1
    base = votes.most_common(1)[0][0] if votes else DISK_BASE
    links = collections.defaultdict(set)
    bad = 0
    for i in road:
        deg = min(b[i * REC + 0x20], 4)
        for s in range(deg):
            p = struct.unpack_from("<I", b, i * REC + 0x10 + 4 * s)[0]
            d = p - base
            if d % REC or not 0 <= d // REC < N * N or kind[d // REC] != 3:
                bad += 1
                continue
            j = d // REC
            links[i].add(j)
            links[j].add(i)

    def hops(a, goal, limit=40):
        seen, q = {a: 0}, collections.deque([a])
        while q:
            c = q.popleft()
            if seen[c] >= limit:
                continue
            for n in links[c]:
                if n not in seen:
                    seen[n] = seen[c] + 1
                    if n == goal:
                        return seen[n]
                    q.append(n)
        return None

    roadset = set(road)
    found = []
    for i in road:
        c, r = i % N, i // N
        for dr in (0, 1):
            for dc in (-1, 0, 1):
                if dr == 0 and dc <= 0:
                    continue
                j = (r + dr) * N + c + dc
                if j not in roadset or j in links[i]:
                    continue
                h = hops(i, j)
                if h is None or h > 3:
                    dy = abs(pts[i][1] - pts[j][1])
                    found.append((i, j, h, dy))
    # cluster by 40 m
    clusters = []
    for i, j, h, dy in found:
        x, _, z = pts[i]
        for cl in clusters:
            if abs(cl["x"] - x) < 40 and abs(cl["z"] - z) < 40:
                cl["pairs"].append((h, dy))
                break
        else:
            clusters.append({"x": x, "z": z, "y": pts[i][1], "pairs": [(h, dy)]})
    print(f"\n=== {folder}")
    print(f"traffic cells {len(road)}, link base {base:#x}{' (disk)' if base == DISK_BASE else ' (live)'}, "
          f"unreadable links {bad}")
    print(f"touching but not linked, and more than 3 links apart along the road (or not joined at all): {len(found)} pairs "
          f"in {len(clusters)} places")
    for cl in sorted(clusters, key=lambda c: -len(c["pairs"]))[:40]:
        hs = [h for h, _ in cl["pairs"]]
        far = [h for h in hs if h is not None]
        print(f"  at x {cl['x']:7.1f} z {cl['z']:7.1f} y {cl['y']:6.1f}: {len(cl['pairs'])} pairs, along the road "
              f"{min(far) if far else '-'}..{max(far) if far else '-'} links{' (some not joined)' if None in hs else ''}, "
              f"height step up to {max(d for _, d in cl['pairs']):.1f} m")


def main():
    for folder in (sys.argv[1:] or DEFAULT):
        analyse(folder)


if __name__ == "__main__":
    main()
