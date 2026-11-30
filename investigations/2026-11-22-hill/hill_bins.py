"""hill_bins.py - the hillprobe log split up: is the weak pull the same on every slope / speed (a clean scale, like
crdrive's hill_back) or does it change (tyre friction, wheels off the ground, damping)? Two-term fit too:
a = A x (-g sin) + B x (-0.105 v), A = gravity's share, B = the drag's share."""
import csv
import math
import sys

G, DAMP = 9.81, 0.105
rows = [(float(r["t"]), float(r["v_fwd_ms"]), float(r["slope"]), float(r["pedal"]), float(r["F"]), int(r["physics"]))
        for r in csv.DictReader(open(sys.argv[1]))]
pts = []
for i in range(len(rows)):
    j0, j1 = i, i
    while j0 > 0 and rows[i][0] - rows[j0][0] < 0.1:
        j0 -= 1
    while j1 < len(rows) - 1 and rows[j1][0] - rows[i][0] < 0.1:
        j1 += 1
    dt = rows[j1][0] - rows[j0][0]
    if dt < 0.12:
        continue
    if not all(rows[k][3] <= 0 and rows[k][4] <= 1.0 and rows[k][5] == 1 for k in range(j0, j1 + 1)):
        continue
    # skip jolts (landings, bumps): the slope must be steady over the window
    if max(abs(rows[k][2] - rows[i][2]) for k in range(j0, j1 + 1)) > 0.03:
        continue
    t, v, s = rows[i][0], rows[i][1], rows[i][2]
    if abs(s) < 0.08 or abs(v) < 0.5:
        continue
    pts.append((v, s, (rows[j1][1] - rows[j0][1]) / dt))
print(f"{len(pts)} steady coasting samples")


def fit1(q):
    e = [-G * s - DAMP * v for v, s, a in q]
    return sum(a * x for (v, s, a), x in zip(q, e)) / sum(x * x for x in e)


def fit2(q):
    # least squares a = A x gx + B x dx
    gx = [-G * s for v, s, a in q]
    dx = [-DAMP * v for v, s, a in q]
    aa = [a for v, s, a in q]
    s11 = sum(x * x for x in gx); s22 = sum(x * x for x in dx); s12 = sum(x * y for x, y in zip(gx, dx))
    b1 = sum(x * y for x, y in zip(gx, aa)); b2 = sum(x * y for x, y in zip(dx, aa))
    det = s11 * s22 - s12 * s12
    return (b1 * s22 - b2 * s12) / det, (s11 * b2 - s12 * b1) / det


A, B = fit2(pts)
print(f"two-term fit: gravity share {A:.3f}, drag share {B:.3f}")
print("by slope (deg along the nose): samples, share of (gravity + drag), mean accel m/s^2 vs full gravity")
for lo, hi in ((-40, -15), (-15, -5), (5, 15), (15, 25), (25, 35), (35, 45), (45, 70)):
    q = [p for p in pts if lo <= math.degrees(math.asin(max(-1, min(1, p[1])))) < hi]
    if len(q) < 20:
        continue
    ma = sum(a for v, s, a in q) / len(q)
    mg = sum(-G * s for v, s, a in q) / len(q)
    print(f"  {lo:+3d}..{hi:+3d}: {len(q):5d}  {fit1(q):.2f}   {ma:+.2f} vs {mg:+.2f}")
print("by speed (km/h along the nose):")
for lo, hi in ((-40, -20), (-20, -8), (-8, -2), (2, 8), (8, 25)):
    q = [p for p in pts if lo <= p[0] * 3.6 < hi]
    if len(q) < 20:
        continue
    print(f"  {lo:+3d}..{hi:+3d}: {len(q):5d}  {fit1(q):.2f}")
