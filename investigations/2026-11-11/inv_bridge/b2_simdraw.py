"""Simulate grid.rs draw_with (traffic) for a line drawn along the long bridge deck on the FACTORY route grid, with
height = line_y (deck + 0.2). Reports what the editor's code would do to each cell. Pure port of grid.rs raster +
draw_with's per-cell branch (cur == kind -> adopt; can_place; network_height reach 2)."""
import sys, os, math, struct
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "b1_history.py")).read().split("fact = common")[0].replace("os.path.abspath(__file__)", repr(os.path.abspath(sys.argv[0]))))

fact = common.pmap(common.ST, "World")["Data/Landscape/GlobalRoute.dat"]


def cell_of(x, z):
    return int(math.floor((x + 1200) / 4)), int(math.floor((1200 - z) / 4))


def centre(c, r):
    return -1200 + (c + .5) * 4, 1200 - (r + .5) * 4


def nearest_on(p, a, b):
    dx, dz = b[0] - a[0], b[1] - a[1]
    l = dx * dx + dz * dz
    t = min(max(((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l, 0), 1)
    return a[0] + t * dx, a[1] + t * dz


def raster(a, b):
    out = []
    c0, r0 = cell_of(*a); c1, r1 = cell_of(*b)
    dc, dr = c1 - c0, r1 - r0
    n = max(abs(dc), abs(dr))
    for s in range(n + 1):
        t = s / n
        c = c0 + round(dc * t); r = r0 + round(dr * t)
        if out and out[-1][:2] == (c, r):
            continue
        x, z = nearest_on(centre(c, r), a, b)
        out.append((c, r, x, z))
    i = 0
    while i + 2 < len(out):
        if abs(out[i][0] - out[i + 2][0]) <= 1 and abs(out[i][1] - out[i + 2][1]) <= 1:
            out.pop(i + 1)
        else:
            i += 1
    return out


kind = lambda c, r: struct.unpack_from("<I", fact, (r * N + c) * 48)[0]
ypt = lambda c, r: struct.unpack_from("<f", fact, (r * N + c) * 48 + 8)[0]
a = (1046.291, 783.959); b = (1030.67, 371.11)
cells = raster(a, b)
own = set()
stats = dict(adopted=0, pave_replaced=0, ground_y=0, deck_y=0, offdeck=0)
lines = []
for c, r, x, z in cells:
    k = kind(c, r)
    d = deck_y(x, z)
    if k == 3:
        stats["adopted"] += 1
        lines.append(f"({c},{r}) ADOPTED shipped box y {ypt(c, r):.2f}, deck {d if d is None else round(d, 2)} -> deck chain links to it")
        continue
    # network_height: nearest kind-3 within 2 cells (Chebyshev), not own
    best = None
    for rr in range(r - 2, r + 3):
        for cc in range(c - 2, c + 3):
            if kind(cc, rr) == 3 and (cc, rr) not in own:
                dd = max(abs(cc - c), abs(rr - r))
                if best is None or dd < best[0]:
                    best = (dd, ypt(cc, rr), (cc, rr))
    if d is None:
        stats["offdeck"] += 1
    if k == 4:
        stats["pave_replaced"] += 1
    if best is not None and d is not None:
        stats["ground_y"] += 1
        lines.append(f"({c},{r}) kind{k} NEW box takes y {best[1]:.2f} of shipped {best[2]} (deck {d:.2f}, {d - best[1]:.1f} m too low)")
    else:
        stats["deck_y"] += 1
    own.add((c, r))
print(len(cells), stats)
open(os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])), "b2_simdraw.txt"), "w").write(f"{len(cells)} cells {stats}\n" + "\n".join(lines))
