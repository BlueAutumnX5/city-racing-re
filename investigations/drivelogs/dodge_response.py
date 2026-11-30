r"""dodge_response.py <drivelog.jsonl> - READ the drive log (2026-11-28): how fast do REAL traffic cars move sideways when
Smart traffic tells them to move over (flag 1)? Per dodge start: speed, then the sideways distance (perpendicular to
the heading at the start, signed toward the side it moves to) after 0.5 / 1.0 / 1.5 / 2.0 s, and when it reached 1 m /
2 m. The sim's dodge (traffic_tests dodge_time_way) reaches 2 m in 0.7-1.4 s; this says what the game does."""
import json
import math
import sys

recs = [json.loads(x) for x in open(sys.argv[1], encoding="utf-8") if x.startswith("{")]
hist = {}
for r in recs:
    for c in r["cars"]:
        if c["role"] != "traffic" or "td" not in c:
            continue
        hist.setdefault(c["id"], []).append((r["t"], c["x"], c["z"], c["f"], c["v"], c["td"]["flags"], c["td"]["off"]))

rows = []
for cid, h in hist.items():
    i = 1
    while i < len(h):
        if h[i][5] & 1 and not h[i - 1][5] & 1 and h[i][0] - h[i - 1][0] < 0.3:
            t0, x0, z0, f0, v0, _, off = h[i]
            fl = math.hypot(*f0)
            if fl < 1e-3:
                i += 1
                continue
            fx, fz = f0[0] / fl, f0[1] / fl
            rx, rz = fz, -fx                       # right of travel (x right, z forward)
            side = 1.0 if off > 0 else -1.0 if off < 0 else 0.0
            pts = {}
            reach1 = reach2 = None
            bad = False
            for j in range(i, len(h)):
                t, x, z = h[j][0], h[j][1], h[j][2]
                if t - t0 > 2.6:
                    break
                if j > i and (h[j][0] - h[j - 1][0] > 0.4 or math.hypot(x - h[j - 1][1], z - h[j - 1][2]) > 8):
                    bad = True                     # gap in the log or a teleport
                    break
                lat = ((x - x0) * rx + (z - z0) * rz) * (side if side else 1.0)
                for k in (0.5, 1.0, 1.5, 2.0, 2.5):
                    if k not in pts and t - t0 >= k:
                        pts[k] = lat
                if reach1 is None and lat >= 1.0:
                    reach1 = t - t0
                if reach2 is None and lat >= 2.0:
                    reach2 = t - t0
            if not bad and 2.0 in pts:
                rows.append((v0, pts, reach1, reach2, off))
            i += 1
            continue
        i += 1


def q(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(p * len(xs)))] if xs else float("nan")


print(f"{len(rows)} dodge starts with 2 s of clean log")
for lo, hi in ((0, 10), (10, 25), (25, 40), (40, 200)):
    rs = [r for r in rows if lo <= abs(r[0]) < hi]
    if not rs:
        continue
    line = f"  start {lo:3}-{hi:3} km/h: n {len(rs):4}"
    for k in (0.5, 1.0, 1.5, 2.0):
        line += f"  {k}s p50 {q([r[1][k] for r in rs], .5):+5.2f} p90 {q([r[1][k] for r in rs], .9):+5.2f}"
    r1 = [r[2] for r in rs if r[2] is not None]
    r2 = [r[3] for r in rs if r[3] is not None]
    line += f" | 1 m reached {len(r1)}/{len(rs)} (p50 {q(r1, .5):.2f} s)  2 m {len(r2)}/{len(rs)} (p50 {q(r2, .5):.2f} s)"
    print(line)
