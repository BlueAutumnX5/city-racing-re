r"""uturnroutes.py - READ ONLY (2026-11-29): would the GAME'S OWN route builder take a jammed car back out after a
turn-around? (the player's pick: "blocked for good -> turn around + new route").

For traffic cars that stood 20 s+ in a queue in the drive logs, the builder 0x00432760 (Unicorn via racesim, the live
RE World, exactly as trafficjoin.py / crdrive cr_hp_traffic call it) is asked for a route from where the car stands
toward a point 100 m BEHIND it (start = its position, far = position - 100 m x its heading), 3 times each (the walk is
random). Measured, in the car's frame (+ = its right, along + = ahead):
  built      the builder returned 2+ points
  back       the route's first leg heads back the way the car came (cos < -0.5 to its heading)
  lane       new[0..2] sideways place: about -3..-4 m = the opposite lane (where a turned car drives); about 0 = its own
             lane line (the builder's lane shift picks the lane by direction)
  start      how far new[0] is from the car (m)
  rejam      the route comes back within 25 m of the jam spot after first leaving it by 60 m (a loop round the block
             back into the jam), within its first 300 m
  variety    the 3 builds differ (not the same first 5 points)
USAGE  py uturnroutes.py [max cars=60]"""
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(WORK, "investigations", "2026-11-28-hairpin"))
import racesim  # noqa: E402
from trafficjoin import build  # noqa: E402
from jams import load, stood_times, leader  # noqa: E402

LOGS = ["004515", "005956", "010313", "010942", "013023", "014123"]


def main():
    limit = int(sys.argv[1]) if len(sys.argv) > 1 else 60
    picks, seen = [], set()
    for name in LOGS:
        rows = load(os.path.join(WORK, "investigations", "drivelogs", f"drivelog_20261129_{name}.jsonl"))
        stood = stood_times(rows)
        for k in range(0, len(rows), 10):
            r = rows[k]
            cars = r["cars"] + [dict(r["you"], role="you")]
            for c in r["cars"]:
                if c["role"] != "traffic" or abs(c["v"]) >= 2 or stood[k].get(c["id"], 0) < 20:
                    continue
                key = (round(c["x"] / 15), round(c["z"] / 15))
                if key in seen or leader(c, cars) is None:
                    continue
                seen.add(key)
                picks.append((name, r["t"], c))
    picks = picks[:limit]
    sim = racesim.Sim(["modsect", "hlsect", "keeplinks", "linkpath"])
    print(f"{len(picks)} jammed cars (one per 15 m spot); the builder on {os.environ.get('RACESIM_WORLD', 'the live World')}")
    st = dict(n=0, built=0, back=0, opp_lane=0, own_lane=0, rejam=0, varied=0, far_start=0)
    lanes, starts = [], []
    for name, t, c in picks:
        fx, fz = c["f"]
        n = math.hypot(fx, fz) or 1.0
        fx, fz = fx / n, fz / n
        start = (c["x"], c["y"], c["z"])
        far = (c["x"] - 100 * fx, c["y"], c["z"] - 100 * fz)
        st["n"] += 1
        firsts = []
        ok_any = False
        for rep in range(3):
            new = build(sim, start, far)
            if len(new) < 3:
                continue
            firsts.append(tuple(round(p[0], 1) for p in new[:5]))
            if rep:
                continue
            ok_any = True
            rel = lambda p: ((p[0] - c["x"]) * fx + (p[2] - c["z"]) * fz, (p[0] - c["x"]) * fz - (p[2] - c["z"]) * fx)
            a0, s0 = rel(new[0])
            a1, s1 = rel(new[1])
            leg = (new[1][0] - new[0][0], new[1][2] - new[0][2])
            cos = (leg[0] * fx + leg[1] * fz) / (math.hypot(*leg) or 1)
            st["back"] += cos < -0.5
            lane = (s0 + s1 + rel(new[2])[1]) / 3
            lanes.append(lane)
            st["opp_lane"] += -5.5 < lane < -1.8
            st["own_lane"] += -1.0 < lane < 1.0
            d0 = math.hypot(a0, s0)
            starts.append(d0)
            st["far_start"] += d0 > 10
            # back into the jam: after leaving 60 m+, within 25 m again, inside the first 300 m of the route
            gone, length, prev = False, 0.0, new[0]
            for p in new[1:]:
                length += math.hypot(p[0] - prev[0], p[2] - prev[2])
                prev = p
                if length > 300:
                    break
                dj = math.hypot(p[0] - c["x"], p[2] - c["z"])
                if dj > 60:
                    gone = True
                elif gone and dj < 25:
                    st["rejam"] += 1
                    break
        st["built"] += ok_any
        st["varied"] += len(set(firsts)) > 1
    q = lambda L, f: sorted(L)[int(f * (len(L) - 1))] if L else float("nan")
    print(st)
    print(f"  lane of the new route (car frame, + = right): p10 {q(lanes, .1):+.1f} p50 {q(lanes, .5):+.1f} "
          f"p90 {q(lanes, .9):+.1f} m;  first point from the car: p50 {q(starts, .5):.1f} p90 {q(starts, .9):.1f} m")
    return 0


if __name__ == "__main__":
    sys.exit(main())
