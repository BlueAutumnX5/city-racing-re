r"""headcensus.py - READ-ONLY: what holds jammed traffic up, weighted by time. Once a second, every traffic car within
150 m of you that has stood 5 s or more is followed to the HEAD of its queue (jams.py leader rule), and that second is
charged to the head's reason:
  face      the head holds (H2) for a car nose to nose (heading difference > 150, < 8 m ahead)
  knot      the head holds (H2) for a car standing ACROSS its path (30..150 degrees)
  sameway   the head holds (H2) for a car going its way but beside its lane line (cut in / half in the lane)
  static    the head holds (H2) and no car is in front: a static thing (a ray hit: pole, wall, board)
  giveway   the head holds by the RULES (H1)
  wedged    the head wants to go (no hold) and stands: stuck on the ground / against something
  escape    the head is in the escape planner (E) or the stock unstick (state 5)
  wreck / cop / racer / you   the head is a wreck (state 0) or not traffic
  slowmove  the head is moving (< 2 km/h counts as standing): a slow queue, not a jam
USAGE  headcensus.py log.jsonl [log2 ...]"""
import math
import sys
from collections import defaultdict

sys.path.insert(0, __file__.rsplit("\\", 1)[0])
from jams import load, stood_times, leader, ahead, heading_diff  # noqa: E402


def reason(h, cars, st):
    if h["role"] != "traffic":
        return {"police": "cop"}.get(h["role"], h["role"])
    if abs(h["v"]) >= 2.0:
        return "slowmove"
    td = h.get("td")
    if h.get("st") == 0:
        return "wreck"
    if h.get("st") == 5 or (td and td["flags"] & 16):
        return "escape"
    if td is None:
        return "no-data"
    if td["flags"] & 8:
        why = (td["flags"] >> 8) & 0xFF
        if why == 1:
            return "giveway"
        near = None
        for o in cars:
            if o["id"] == h["id"]:
                continue
            al, sd = ahead(h, o)
            if 0 < al < 10 and abs(sd) < 4.5:
                d = math.hypot(al, sd)
                if near is None or d < near[0]:
                    near = (d, o)
        if near is None:
            return "static"
        hd = heading_diff(h, near[1])
        return "face" if hd > 150 else "knot" if hd > 30 else "sameway"
    return "wedged"


def main():
    secs = defaultdict(float)
    heads = defaultdict(set)
    total = 0.0
    for path in sys.argv[1:]:
        rows = load(path)
        stood = stood_times(rows)
        last = -1e9
        for k, r in enumerate(rows):
            if r["t"] - last < 1.0:
                continue
            last = r["t"]
            you = r["you"]
            if math.isnan(you["x"]) or math.isnan(you["z"]):
                continue        # 01:08 log: your car went NaN (the black screen) - every distance test passes on NaN
            cars = r["cars"] + [dict(you, role="you", st=-1, td=None)]
            st = stood[k]
            standing = {c["id"]: c for c in r["cars"] if c["role"] == "traffic" and abs(c["v"]) < 2.0}
            for c in standing.values():
                if st.get(c["id"], 0) < 5 or math.hypot(c["x"] - you["x"], c["z"] - you["z"]) > 150:
                    continue
                x, seen = c, {c["id"]}
                for _ in range(40):
                    L = leader(x, cars)
                    if L is None:
                        break
                    nxt = L[1]
                    if nxt["id"] in seen:
                        break
                    seen.add(nxt["id"])
                    x = nxt
                    if nxt["id"] not in standing:
                        break
                why = reason(x, cars, st)
                secs[why] += 1.0
                heads[why].add((path, x["id"]))
                total += 1.0
    print(f"jammed car-seconds (traffic standing 5 s+, within 150 m of you): {total:.0f}")
    for k, v in sorted(secs.items(), key=lambda kv: -kv[1]):
        print(f"  {k:9} {v:7.0f}  {100 * v / total:5.1f} %   ({len(heads[k])} different heads)")


if __name__ == "__main__":
    main()
