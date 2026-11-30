r"""sim_routes.py - READ ONLY (2026-11-28): route chains from the player's world for crdrive's hairpin sim
(hairpin_tests.rs sim_old_vs_new_on_the_players_roads, HP_ROUTES=<this output>).
Each line = one route "x z x z ...": a walk along the AI road cells (kind 3) - at a junction the straightest way on -
through the 40 worst bends of geom.py (starting 30 cells before) plus 80 random stretches, 70 cells each, then the
builder's smoothing (0x00432760: 2 passes of a 3-point average, ends kept).
USAGE  py sim_routes.py [Data folder] > sim_routes.txt"""
import math
import random
import sys

import geom


def walk(links, xz, a, b, n):
    ch = [a, b]
    while len(ch) < n:
        cur, prev = ch[-1], ch[-2]
        nx = [j for j in links[cur] if j != prev and j not in ch[-6:]]
        if not nx:
            break
        h = (xz[cur][0] - xz[prev][0], xz[cur][1] - xz[prev][1])
        def straight(j):
            d = (xz[j][0] - xz[cur][0], xz[j][1] - xz[cur][1])
            return -(h[0] * d[0] + h[1] * d[1]) / (math.hypot(*h) * math.hypot(*d) + 1e-9)
        ch.append(min(nx, key=straight))
    return ch


def smooth(P):
    P = [list(p) for p in P]
    for _ in range(2):
        Q = [p[:] for p in P]
        for i in range(1, len(P) - 1):
            Q[i] = [(P[i - 1][k] + P[i][k] + P[i + 1][k]) / 3 for k in range(2)]
        P = Q
    return P


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else geom.RE_DATA
    b, road, pts, links = geom.graph(folder)
    xz = {i: (p[0], p[2]) for i, p in pts.items()}
    # the worst bends: cells with 2 links, heading change over +-2 cells
    def bend(c):
        if len(links[c]) != 2:
            return 0
        a, d = list(links[c])
        h1 = math.atan2(xz[c][0] - xz[a][0], xz[c][1] - xz[a][1])
        h2 = math.atan2(xz[d][0] - xz[c][0], xz[d][1] - xz[c][1])
        return abs((h2 - h1 + math.pi) % (2 * math.pi) - math.pi)
    ranked = sorted((c for c in road if len(links[c]) == 2), key=bend, reverse=True)
    seeds, chosen = [], []
    for c in ranked:
        if all(math.dist(xz[c], xz[q]) > 40 for q in chosen):
            chosen.append(c)
        if len(chosen) >= 40:
            break
    rnd = random.Random(20261128)
    two = [c for c in road if len(links[c]) == 2]
    chosen += rnd.sample(two, 80)
    out = 0
    for c in chosen:
        # walk 30 cells back from the bend, then turn round and walk 70 cells forward through it
        a = next(iter(links[c]))
        back = walk(links, xz, c, a, 30)
        if len(back) < 2:
            continue
        start, nxt = back[-1], back[-2]
        ch = walk(links, xz, start, nxt, 70)
        if len(ch) < 30:
            continue
        P = smooth([xz[i] for i in ch])
        print(" ".join(f"{p[0]:.2f} {p[1]:.2f}" for p in P))
        out += 1
    print(f"{out} routes", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
