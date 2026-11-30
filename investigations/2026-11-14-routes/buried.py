r"""buried.py - AI route points (kind 3 road / kind 4 walk) against the ground, read only (2026-11-14).

Reads a Data folder's World.pak: GlobalRoute.dat (360000 x 48-byte cells: +0 kind, +4 x y z) and AltitudeMap.dat
(600 x 600 float32, 4 m cells, x = -1200 + 4 col, z = 1200 - 4 row), and compares with the factory map.
Usage: buried.py [data_dir] [--list]
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, WORK)
import crpak  # noqa: E402

S = 600
EDITOR = r"D:\Projects Overflow\City Racing Editor\Data"
STOCK = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
WATER = 12.8  # the player's sea level (racemod water_level_m; the factory has 6.4)
GR, ALT ="Data/Landscape/GlobalRoute.dat", "Data/Landscape/AltitudeMap.dat"


def world(d):
    e, _, p, _ = crpak.load_archive(d, "World")
    m = {n: pl for (n, _, _), pl in zip(e, p)}
    return m[GR], struct.unpack(f"<{S * S}f", m[ALT])


def ground(A, x, z):
    col, row = (x + 1200) / 4, (1200 - z) / 4
    c0, r0 = min(int(col), S - 2), min(int(row), S - 2)
    fx, fz = col - c0, row - r0
    a = lambda rr, cc: A[rr * S + cc]
    return (a(r0, c0) * (1 - fx) * (1 - fz) + a(r0, c0 + 1) * fx * (1 - fz) + a(r0 + 1, c0) * (1 - fx) * fz
            + a(r0 + 1, c0 + 1) * fx * fz)


def points(g, A):
    for i in range(S * S):
        k = struct.unpack_from("<I", g, i * 48)[0]
        if k in (3, 4):
            x, h, z = struct.unpack_from("<3f", g, i * 48 + 4)
            yield i, k, x, h, z, h - ground(A, x, z)


def main():
    d = next((a for a in sys.argv[1:] if not a.startswith("--")), EDITOR)
    g, A = world(d)
    go, Ao = world(STOCK)
    stock = {i: off for i, k, x, h, z, off in points(go, Ao)}
    edited, same, buried, high = [], [], [], []
    for i, k, x, h, z, off in points(g, A):
        mine = g[i * 48:i * 48 + 48] != go[i * 48:i * 48 + 48]
        (edited if mine else same).append(off)
        if off < -0.3:
            buried.append((off, i, k, x, z, mine))
        elif mine and 1.0 < off < 10.0:
            high.append((off, i, k, x, z))
    q = lambda v: sorted(v)[len(v) // 2] if v else float("nan")
    print(f"{d}")
    print(f"  factory cells kept: {len(same):6}  offset min {min(same):+.2f} median {q(same):+.2f}")
    if edited:
        print(f"  edited/new cells:   {len(edited):6}  offset min {min(edited):+.2f} median {q(edited):+.2f}")
    print(f"  buried (< -0.30 m): {len(buried)}   floating 1..10 m over the ground (edited, not a deck level): {len(high)}")
    if "--list" in sys.argv:
        for off, i, k, x, z, mine in sorted(buried):
            print(f"    kind {k} ({x:7.1f},{z:7.1f}) under by {-off:.2f}  {'edited' if mine else 'FACTORY cell'}")
        wet = [t for t in high if ground(A, t[3], t[4]) < WATER]
        land = [t for t in high if ground(A, t[3], t[4]) >= WATER]
        print(f"  floating: {len(wet)} over water (ground under the {WATER} m sea: a road on water, right), {len(land)} on land:")
        for off, i, k, x, z in sorted(land, reverse=True):
            print(f"    high kind {k} ({x:7.1f},{z:7.1f}) over by {off:.2f}, ground {ground(A, x, z):.2f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
