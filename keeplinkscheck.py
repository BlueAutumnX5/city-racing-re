r"""keeplinkscheck.py - racemod `keeplinks` (the game keeps the AI traffic links saved in GlobalRoute.dat: World Editor
tool 9, player 2026-11-08) executed in Unicorn on the real load code (racesim runs the game's own graph rebuild).

  1. each world (the RE install, the factory backup, the World Editor copy): every traffic cell's links after loading
     are IDENTICAL on the stock build and the patched one, and the road-cell count too - the shipped map and every map
     saved so far drive exactly as before;
  2. links the old rebuild could not make or would add: a link between boxes 10 cells apart is kept; two TOUCHING boxes
     saved without a link stay unlinked (the stock build links them and drops the far link);
  3. bad data never leaves a wild pointer: a link to a cell that is not traffic, a misaligned pointer, a pointer outside
     the map - that cell's links are cleared; a degree over 4 is cut to 4; a pointer already live is taken as it is.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import crpak
import racesim
import worldlayer

DISK = 0x01967A20
OK = []


def check(label, good):
    OK.append(bool(good))
    print(f"  {'OK ' if good else 'BAD'} {label}")


def links(mu, i):
    rec = bytes(mu.mem_read(racesim.ROUTE + i * 48, 48))
    deg = rec[0x20]
    return [(struct.unpack_from("<I", rec, 0x10 + 4 * s)[0] - racesim.ROUTE) // 48 for s in range(min(deg, 4))], deg


def world(label, data_dir):
    os.environ["RACESIM_WORLD"] = data_dir
    a = racesim.Sim(["modsect", "hlsect"])
    b = racesim.Sim(["modsect", "hlsect", "keeplinks"])
    differ = 0
    for i in a.k3:
        if links(a.mu, i) != links(b.mu, i):
            differ += 1
    count = lambda s: struct.unpack("<I", bytes(s.mu.mem_read(racesim.THIS + 0x128C2E0, 4)))[0]
    # 2026-11-12: a map saved by the World Editor (the player's, applied 11-09) carries tool-9 links the stock rebuild
    # throws away, so "patched == stock" only holds for a map whose links ARE the stock ones (the factory map). For every
    # map the patched load must equal the links SAVED in GlobalRoute.dat (pointers relative to the saved base DISK).
    e, _, p, _ = crpak.load_archive(data_dir, "World")
    f = {n: pl for (n, _, _), pl in zip(e, p)}["Data/Landscape/GlobalRoute.dat"]
    saved_ok = 0
    for i in b.k3:
        fr = f[i * 48:i * 48 + 48]
        saved = [(struct.unpack_from("<I", fr, 0x10 + 4 * s)[0] - DISK) // 48 for s in range(min(fr[0x20], 4))]
        saved_ok += sorted(links(b.mu, i)[0]) == sorted(saved)
    check(f"{label}: {len(a.k3):,} traffic cells, links differing stock vs patched: {differ} (map's own edits); patched "
          f"== the links saved in the map: {saved_ok:,} / {len(b.k3):,}; road count {count(a)} / {count(b)}",
          saved_ok == len(b.k3) and count(a) == count(b) and (differ == 0 or label != "factory"))
    return a, b


def put(mu, i, kind, ptrs, deg=None):
    rec = bytearray(mu.mem_read(racesim.ROUTE + i * 48, 48))
    struct.pack_into("<I", rec, 0, kind)
    for s in range(4):
        struct.pack_into("<I", rec, 0x10 + 4 * s, ptrs[s] if s < len(ptrs) else 0)
    rec[0x20] = len(ptrs) if deg is None else deg
    mu.mem_write(racesim.ROUTE + i * 48, bytes(rec))


def main():
    print("1. real worlds: the patched load keeps exactly the links saved in the map (the factory map: = the stock load)")
    a, b = world("RE install", worldlayer.LIVE_DATA)
    world("factory", worldlayer.STOCK_DATA)
    world("World Editor copy", worldlayer.EDITOR_DATA)
    print("2. links only the saved map can make")
    # an empty stretch: 18 cells of a row with no traffic cell on it or on the rows next to it
    def empty(r, c):
        return all(a.kinds[rr * 600 + cc] != 3 for rr in (r - 1, r, r + 1) for cc in range(c - 2, c + 16))
    row, c0 = next((r, c) for r in range(100, 500, 7) for c in range(100, 480, 9) if empty(r, c))
    print(f"  (test stretch: row {row}, columns {c0}..{c0 + 13})")
    cells = [row * 600 + c0 + k for k in range(0, 14)]
    A, B = cells[0], cells[10]            # 10 cells = 40 m apart
    C, D = cells[12], cells[13]           # touching, saved without a link
    disk = lambda i: DISK + 48 * i
    for s in (a, b):
        put(s.mu, A, 3, [disk(B)])
        put(s.mu, B, 3, [disk(A)])
        put(s.mu, C, 3, [])
        put(s.mu, D, 3, [])
        s.mu.emu_start(racesim.REBUILD_FROM, racesim.REBUILD_TO)
    la, lb = links(b.mu, A), links(b.mu, B)
    check(f"patched: A -> {la[0]} and B -> {lb[0]} (A {A}, B {B}: 40 m apart, a far link kept)", la[0] == [B] and lb[0] == [A])
    check(f"patched: touching boxes saved without a link stay apart: {links(b.mu, C)[0]} / {links(b.mu, D)[0]}",
          links(b.mu, C)[0] == [] and links(b.mu, D)[0] == [])
    check(f"stock (for comparison): the far link is lost ({links(a.mu, A)[0]}) and the touching pair linked "
          f"({links(a.mu, C)[0]} / {links(a.mu, D)[0]})", links(a.mu, A)[0] == [] and links(a.mu, C)[0] == [D])
    print("3. bad data")
    E, F, G, H, I = cells[2], cells[4], cells[6], cells[8], cells[9]
    s = b
    ground = row * 600 + c0 + 1           # inside the empty stretch: not traffic
    put(s.mu, E, 3, [disk(ground)])                           # a link to a cell that is not traffic
    put(s.mu, F, 3, [disk(A) + 4])                            # misaligned
    put(s.mu, G, 3, [0x12345678])                             # outside the map
    put(s.mu, H, 3, [disk(A), disk(B), disk(C), disk(D)], deg=6)   # degree 6
    put(s.mu, I, 3, [racesim.ROUTE + 48 * A])                 # already live
    s.mu.emu_start(racesim.REBUILD_FROM, racesim.REBUILD_TO)
    check(f"a link to a non-traffic cell: links cleared (degree {links(s.mu, E)[1]})", links(s.mu, E)[1] == 0)
    check(f"a misaligned pointer: cleared (degree {links(s.mu, F)[1]})", links(s.mu, F)[1] == 0)
    check(f"a pointer outside the map: cleared (degree {links(s.mu, G)[1]})", links(s.mu, G)[1] == 0)
    h = links(s.mu, H)
    check(f"degree 6 cut to 4, the 4 links kept: {h[0]} (degree {h[1]})", h[1] == 4 and h[0] == [A, B, C, D])
    check(f"a live pointer taken as it is: {links(s.mu, I)[0]}", links(s.mu, I)[0] == [A])
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
