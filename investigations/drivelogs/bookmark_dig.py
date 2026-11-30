"""bookmark_dig.py - for each bookmark of a drive log: the traffic car that was hit (closest at the moment your speed
dropped), its AI decision row every sample in the 3 s before (flags, target offset 'off', 'gap', threat = you?,
time to you 'tt', where it thinks you pass 'tl') and its REAL sideways movement in its own frame."""
import json
import math
import sys

LOG = sys.argv[1]
recs = [json.loads(x) for x in open(LOG, encoding="utf-8") if x.startswith("{")]
FL = [(1, "MOVE"), (2, "brace"), (4, "round"), (8, "hold"), (16, "escape"), (32, "racer")]
marks = [i for i, r in enumerate(recs) if r["mark"]]
for mi in marks:
    t0 = recs[mi]["t"]
    lo = next(i for i in range(mi, -1, -1) if recs[i]["t"] <= t0 - 4.0 or i == 0)
    # the hit: the sample with the largest speed drop in the window
    drop, hit = 0.0, lo
    for i in range(lo + 1, mi + 1):
        dv = abs(recs[i - 1]["you"]["v"]) - abs(recs[i]["you"]["v"])
        if dv > drop:
            drop, hit = dv, i
    me = recs[hit]["you"]
    near = min(recs[hit]["cars"], key=lambda c: math.hypot(c["x"] - me["x"], c["z"] - me["z"]), default=None)
    print(f"=== bookmark {t0:.1f} s: your speed drop {drop:.0f} km/h at {recs[hit]['t']:.1f} s; hit car {near and hex(near['id'])}")
    if not near:
        continue
    cid = near["id"]
    prev = None
    for i in range(max(0, hit - 30), min(len(recs), hit + 3)):
        r = recs[i]
        c = next((c for c in r["cars"] if c["id"] == cid), None)
        if not c:
            continue
        y = r["you"]
        fx, fz = c["f"]
        rx, rz = fz, -fx                                        # the car's right
        side = 0.0
        if prev:
            dt = r["t"] - prev[0]
            side = ((c["x"] - prev[1]) * rx + (c["z"] - prev[2]) * rz) / dt if dt > 0 else 0.0
        prev = (r["t"], c["x"], c["z"])
        dx, dz = y["x"] - c["x"], y["z"] - c["z"]
        along = dx * fx + dz * fz
        lat = dx * rx + dz * rz
        td = c.get("td")
        if td:
            fl = ",".join(n for b, n in FL if td["flags"] & b) or "-"
            dec = f"{fl:12} off {td['off']:+5.2f} gap {td['gap']:5.1f} threat={'YOU' if td['threat'] == y['id'] else hex(td['threat'])} tt {td['tt']:4.2f} tl {td['tl']:+5.2f}"
        else:
            dec = "(no decision row)"
        print(f"  {r['t']:6.1f}  you {y['v']:6.1f} km/h at {along:+6.1f} m behind/ahead, {lat:+5.2f} m to its right | car {c['v']:5.1f} km/h side {side:+5.2f} m/s | {dec}")
