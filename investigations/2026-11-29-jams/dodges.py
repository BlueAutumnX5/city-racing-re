r"""dodges.py - READ-ONLY: every time a traffic car started MOVING OVER (drive-log flag 1) for YOU, in one or more drive
logs. For each dodge, in the car's frame AT THE START (its position + heading then):
  pass   where you really went past that spot (your sideways place when you were level with it; + = its right) -
         |pass| >= 3.5 m: you were a lane away = the move was NOT needed (the player's 9 key: "scaredy cat")
  cross  your sideways speed across its heading at the start (m/s): > 4 = you were CROSSING its lane (a diagonal), a
         side-step cannot beat that (the 0 key: two cars moved INTO you this way)
  toward the car moved toward the side you were on at the start (its first 1 s of sideways movement vs your side)
  hit    you came within 2.5 m of the car (centre to centre) in the next 3 s
USAGE  dodges.py log.jsonl [log2 ...]"""
import math
import sys

sys.path.insert(0, __file__.rsplit("\\", 1)[0])
from jams import load  # noqa: E402


def frame(c):
    fx, fz = c["f"]
    n = math.hypot(fx, fz) or 1.0
    return fx / n, fz / n


def main():
    tot = dict(n=0, unneeded=0, crossing=0, toward=0, hit=0, hit_cross=0, hit_toward=0, slow_you=0)
    samples = []
    for path in sys.argv[1:]:
        rows = load(path)
        by = [{c["id"]: c for c in r["cars"]} for r in rows]
        dodging = {}
        for k, r in enumerate(rows):
            you = r["you"]
            if math.isnan(you["x"]) or math.isnan(you["z"]):
                continue        # your car went NaN (01:08 black screen): no frame to measure in
            for c in r["cars"]:
                td = c.get("td")
                on = bool(td and td["flags"] & 1 and td["threat"] == you["id"])
                was = dodging.get(c["id"], False)
                dodging[c["id"]] = on
                if not on or was or c["role"] != "traffic":
                    continue
                # a dodge for you starts here
                fx, fz = frame(c)
                x0, z0 = c["x"], c["z"]
                rel = lambda px, pz: ((px - x0) * fx + (pz - z0) * fz, (px - x0) * fz - (pz - z0) * fx)
                al0, sd0 = rel(you["x"], you["z"])
                # your velocity across its heading: from the next sample
                cross = 0.0
                if k + 1 < len(rows):
                    y1 = rows[k + 1]["you"]
                    dt = max(rows[k + 1]["t"] - r["t"], 0.05)
                    a1, s1 = rel(y1["x"], y1["z"])
                    cross = abs(s1 - sd0) / dt
                # where you went past (along crosses 0), within 4 s; the car's own sideways move in its first 1 s
                pass_lat, hit, moved = None, False, 0.0
                prev = (al0, sd0)
                for j in range(k + 1, len(rows)):
                    if rows[j]["t"] - r["t"] > 4.0:
                        break
                    y = rows[j]["you"]
                    a, s = rel(y["x"], y["z"])
                    if pass_lat is None and (prev[0] > 0) != (a > 0):
                        w = prev[0] / (prev[0] - a) if prev[0] != a else 0.0
                        pass_lat = prev[1] + (s - prev[1]) * w
                    prev = (a, s)
                    cj = by[j].get(c["id"])
                    if cj:
                        if rows[j]["t"] - r["t"] <= 3.0 and math.hypot(cj["x"] - y["x"], cj["z"] - y["z"]) < 2.5:
                            hit = True
                        if rows[j]["t"] - r["t"] <= 1.0:
                            moved = rel(cj["x"], cj["z"])[1]
                toward = abs(moved) > 0.2 and (moved > 0) == (sd0 > 0) and abs(sd0) > 0.5
                # the angle between your heading and its line (0 = along it, either way: same way or head-on)
                yf = frame(you)
                cosang = abs(yf[0] * fx + yf[1] * fz)
                off_axis = math.degrees(math.acos(min(1.0, cosang)))
                b = "0-10" if off_axis < 10 else "10-20" if off_axis < 20 else "20-30" if off_axis < 30 else "30+"
                bins = tot.setdefault("bins", {})
                e = bins.setdefault(b, [0, 0, 0, 0])
                e[0] += 1
                e[1] += pass_lat is not None and abs(pass_lat) >= 3.5
                e[2] += hit
                e[3] += toward
                tot["n"] += 1
                if pass_lat is not None and abs(pass_lat) >= 3.5:
                    tot["unneeded"] += 1
                if cross > 4.0:
                    tot["crossing"] += 1
                if toward:
                    tot["toward"] += 1
                if hit:
                    tot["hit"] += 1
                    tot["hit_cross"] += cross > 4.0
                    tot["hit_toward"] += toward
                if you["v"] < 60:
                    tot["slow_you"] += 1
                samples.append((path[-20:-6], r["t"], c["id"], al0, sd0, cross, pass_lat, moved, hit, you["v"]))
    n = tot["n"] or 1
    print(f"dodges for you: {tot['n']}")
    print(f"  NOT needed (you went past 3.5 m+ to the side of where it was): {tot['unneeded']} "
          f"({100 * tot['unneeded'] / n:.0f} %)")
    print(f"  you were CROSSING its lane (> 4 m/s sideways) at the start: {tot['crossing']} ({100 * tot['crossing'] / n:.0f} %)")
    print(f"  it moved TOWARD the side you were on: {tot['toward']} ({100 * tot['toward'] / n:.0f} %)")
    print(f"  you came within 2.5 m within 3 s: {tot['hit']} - of those crossing {tot['hit_cross']}, toward "
          f"{tot['hit_toward']}")
    print(f"  started while you were under 60 km/h: {tot['slow_you']}")
    print("  by your angle off its line (0 = straight along it or head-on; the rule dodges up to 30):")
    for b in ("0-10", "10-20", "20-30", "30+"):
        e = tot.get("bins", {}).get(b)
        if e:
            print(f"    {b:>5} deg: {e[0]:3d} dodges, not needed {e[1]:3d} ({100 * e[1] / e[0]:.0f} %), "
                  f"toward you {e[3]:3d}, you within 2.5 m {e[2]:2d} ({100 * e[2] / e[0]:.1f} %)")
    # where the unneeded ones were: how far ahead you were and how far to the side
    un = [s for s in samples if s[6] is not None and abs(s[6]) >= 3.5]
    if un:
        un_side = sorted(abs(s[4]) for s in un)
        un_pass = sorted(abs(s[6]) for s in un)
        print(f"  unneeded: you were {un_side[len(un_side) // 2]:.1f} m to the side at the start (median), passed "
              f"{un_pass[len(un_pass) // 2]:.1f} m off (median), {sum(1 for s in un if abs(s[6]) < 6)} of them 3.5..6 m "
              f"(the next lane)")
    print("\n  hits (log, t, car, you ahead/side at the start, your sideways speed, where you passed, its move in 1 s):")
    for s in samples:
        if s[8]:
            pl = f"{s[6]:+.1f}" if s[6] is not None else "-"
            print(f"    {s[0]} {s[1]:7.1f} s  {s[2]:08x}  you {s[3]:+6.1f}/{s[4]:+5.1f} m  cross {s[5]:4.1f} m/s  "
                  f"passed {pl}  moved {s[7]:+.1f}  you {s[9]:.0f} km/h")


if __name__ == "__main__":
    main()
