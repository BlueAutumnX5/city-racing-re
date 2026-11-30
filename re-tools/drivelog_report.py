r"""drivelog_report.py - what happened in a drive log (re-tools\drivelog.py, 2026-11-16).

  1. the session: length, your top speed, bookmarks
  2. every BOOKMARK (the 0 key; Scroll Lock before 2026-11-20): 3 s before to 1 s after - your speed / pedals / steering, and each car within 60 m:
     distance, its sideways speed (m/s, + = to ITS right), what it was doing (moving over / bracing / going round /
     holding / escaping), and when YOU were the fast car it acted on: how soon you reach it (s) and where it thinks you
     pass (m, + = its right)
  3. MOVED TOWARD YOU: any traffic car within 80 m whose sideways movement closed the gap to your line by > 0.5 m while
     you closed in - bookmarked or not - with the rule that was active

USAGE  py re-tools\drivelog_report.py [log.jsonl]      (default: the newest in investigations\drivelogs)
"""
import glob
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FLAGS = [(1, "MOVING OVER"), (2, "bracing"), (4, "going round"), (8, "holding"), (16, "escaping"), (32, "racer"),
         (64, "STAYING PUT"),  # 64: 2026-11-28, too slow to move aside for a fast car
         # 2026-11-29 jam rules (crdrive lib.rs td_flags; bits 8-15 are the holding reason):
         (128, "TURNING AROUND"), (1 << 16, "passing a dead queue"), (1 << 17, "backing out of the way"),
         (1 << 18, "rocking out")]


def what(rec):
    td = rec.get("td")
    if not td:
        return "-"
    names = [n for b, n in FLAGS if td["flags"] & b]
    return ",".join(names) if names else "driving"


def side_of(car, x, z):
    """+ = (x, z) is to the car's RIGHT (crdrive traffic.rs right(h) = (h.z, -h.x): north (0, 1) -> right = +x)"""
    fx, fz = car["f"]
    dx, dz = x - car["x"], z - car["z"]
    return dx * fz - dz * fx


def lateral_speed(prev, cur, dt):
    """its sideways speed (m/s, + = to its right) between two samples"""
    fx, fz = cur["f"]
    dx, dz = cur["x"] - prev["x"], cur["z"] - prev["z"]
    return (dx * fz - dz * fx) / dt


def main():
    if len(sys.argv) > 1:
        path = sys.argv[1]
    else:
        logs = sorted(glob.glob(os.path.join(HERE, "investigations", "drivelogs", "drivelog_*.jsonl")))
        if not logs:
            print("no drive logs yet")
            return 1
        path = logs[-1]
    rows = [json.loads(l) for l in open(path, encoding="utf-8") if l.strip()]
    if not rows:
        print("empty log")
        return 1
    print(f"{os.path.basename(path)}: {rows[-1]['t']:.0f} s, {len(rows)} samples, top speed "
          f"{max(r['you']['v'] for r in rows):.0f} km/h, bookmarks {sum(r['mark'] for r in rows)} (0 key), "
          f"{sum(1 for r in rows if r.get('mark9'))} (9 key: made way though you were off to the side), "
          f"{sum(1 for r in rows if r.get('mark8'))} (8 key: traffic jam)")
    by_id = []
    for r in rows:
        by_id.append({c["id"]: c for c in r["cars"]})

    def car_line(k, c):
        you = rows[k]["you"]
        d = math.hypot(c["x"] - you["x"], c["z"] - you["z"])
        lat = ""
        if k > 0 and c["id"] in by_id[k - 1]:
            dt = max(rows[k]["t"] - rows[k - 1]["t"], 0.05)
            lat = f"{lateral_speed(by_id[k - 1][c['id']], c, dt):+5.1f}"
        td = c.get("td") or {}
        threat = ""
        if td.get("threat") == you["id"]:
            threat = f" | YOU in {td['tt']:.1f} s, passing {td['tl']:+.1f} m"
        # where you really are from it, sideways (+ = its right) - the 9 key's question: were you really in its way?
        where = f"  you {side_of(c, you['x'], you['z']):+5.1f} m to its side"
        return (f"      {c['role']:7} {c['id']:#010x} {d:5.1f} m{where}  side {lat:>5} m/s  {c['v']:5.1f} km/h  "
                f"{what(c)}{threat}")

    print("\nBOOKMARKS")
    for k, r in enumerate(rows):
        if not r["mark"] and not r.get("mark9") and not r.get("mark8"):
            continue
        kind = ("9 key: made way though you were off to the side" if r.get("mark9") else
                "8 key: traffic jam" if r.get("mark8") else "0 key")
        print(f"  --- bookmark ({kind}) at {r['t']:.1f} s")
        for j in range(len(rows)):
            if r["t"] - 3.0 <= rows[j]["t"] <= r["t"] + 1.0 and (j - k) % 5 == 0:
                you = rows[j]["you"]
                keys = you.get("keys")
                ctl = (f"keys {keys} (Up Down Left Right Handbrake)" if keys is not None else
                       f"gas {you['thr']:5.0f}  brake {you['ped']:4.0f}  steer {you['steer']:+.2f}")
                print(f"    {rows[j]['t']:6.1f} s  you {you['v']:5.1f} km/h  {ctl}")
                near = sorted((c for c in rows[j]["cars"] if c["role"] == "traffic"),
                              key=lambda c: math.hypot(c["x"] - you["x"], c["z"] - you["z"]))
                for c in near[:4]:
                    if math.hypot(c["x"] - you["x"], c["z"] - you["z"]) < 60:
                        print(car_line(j, c))

    print("\nMOVED TOWARD YOU (sideways > 0.5 m toward your line while you closed in, within 80 m)")
    events = []
    for cid in {c["id"] for r in rows for c in r["cars"] if c["role"] == "traffic"}:
        start = None
        for k in range(1, len(rows)):
            c, p = by_id[k].get(cid), by_id[k - 1].get(cid)
            if not c or not p:
                start = None
                continue
            you, you_p = rows[k]["you"], rows[k - 1]["you"]
            d = math.hypot(c["x"] - you["x"], c["z"] - you["z"])
            d_p = math.hypot(p["x"] - you_p["x"], p["z"] - you_p["z"])
            dt = max(rows[k]["t"] - rows[k - 1]["t"], 0.05)
            ls = lateral_speed(p, c, dt)
            toward = ls * side_of(c, you["x"], you["z"]) > 0 and abs(ls) > 0.3
            if d < 80 and d < d_p and toward:
                if start is None:
                    start = (k, 0.0)
                start = (start[0], start[1] + abs(ls) * dt)
            else:
                if start and start[1] > 0.5:
                    events.append((rows[start[0]]["t"], cid, start[1], start[0], k))
                start = None
    events.sort()
    if not events:
        print("  none")
    for t, cid, moved, k0, k1 in events:
        c = by_id[k0][cid]
        print(f"  {t:6.1f} s  car {cid:#010x} moved {moved:.1f} m toward you over {rows[k1]['t'] - t:.1f} s; "
              f"it was: {what(c)}")
        print(car_line(k0, c))
    return 0


if __name__ == "__main__":
    sys.exit(main())
