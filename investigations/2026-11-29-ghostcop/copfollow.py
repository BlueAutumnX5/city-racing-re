r"""copfollow.py - 2026-11-29 player: "a POLICE CAR CHASED ME! No race, free roam, no wanted level, no lightbar HUD,
no sound or lights on his car. Only this 1 car". From a drive log (re-tools\drivelog.py, 10 Hz, every car within 150 m
with its role): for every police car, the stretches where it stayed near you WHILE YOU MOVED and its nose pointed at
you (a chaser), plus a per-second timeline of the best stretch. READ-ONLY (a file).
USAGE  copfollow.py [log.jsonl] [car_id_hex ...]"""
import glob
import json
import math
import os
import sys

HERE = r"D:\Projects Overflow\City Racing Work"


def main():
    args = sys.argv[1:]
    path = args[0] if args and args[0].endswith(".jsonl") else sorted(
        glob.glob(os.path.join(HERE, "investigations", "drivelogs", "drivelog_*.jsonl")))[-1]
    extra = [int(a, 16) for a in args if not a.endswith(".jsonl")]
    rows = [json.loads(l) for l in open(path, encoding="utf-8") if l.strip()]
    print(os.path.basename(path), len(rows), "samples", f"{rows[-1]['t']:.0f} s")
    roles = {}
    for r in rows:
        for c in r["cars"]:
            roles.setdefault(c["id"], set()).add(c["role"])
    for cid in extra:
        print(f"car {cid:#x}: roles seen {roles.get(cid)}")
    cops = sorted(i for i, rs in roles.items() if "police" in rs)
    print("police cars seen:", ", ".join(f"{c:#x}{'' if roles[c] == {'police'} else ' ' + str(sorted(roles[c]))}"
                                          for c in cops))
    for cid in cops + extra:
        track = []
        for r in rows:
            c = next((c for c in r["cars"] if c["id"] == cid), None)
            if not c:
                track.append(None)
                continue
            you = r["you"]
            dx, dz = you["x"] - c["x"], you["z"] - c["z"]
            d = math.hypot(dx, dz)
            aim = (dx * c["f"][0] + dz * c["f"][1]) / d if d > 0.1 else 1.0   # its nose toward you: 1 = straight at you
            track.append((r["t"], d, c["v"], you["v"], aim, c["role"], c.get("td")))
        # stretches: within 40 m, you faster than 20 km/h, its nose at you (aim > 0.7), it faster than 20 km/h
        best, cur = [], []
        for k, s in enumerate(track):
            if s and s[1] < 40 and abs(s[3]) > 20 and abs(s[2]) > 20 and s[4] > 0.7:
                cur.append(k)
            else:
                if len(cur) > len(best):
                    best = cur
                cur = []
        if len(cur) > len(best):
            best = cur
        if len(best) < 20:          # under 2 s: nothing like a chase
            continue
        t0, t1 = track[best[0]][0], track[best[-1]][0]
        print(f"\n=== {cid:#x} FOLLOWED YOU {t1 - t0:.1f} s ({t0:.1f} .. {t1:.1f} s)")
        lo, hi = max(0, best[0] - 100), min(len(track), best[-1] + 100)
        for k in range(lo, hi, 10):
            s = track[k]
            if not s:
                print(f"  {rows[k]['t']:7.1f} s  (out of range / gone)")
                continue
            t, d, v, yv, aim, role, td = s
            tds = f" td flags {td['flags']} gap {td['gap']}" if td else ""
            print(f"  {t:7.1f} s  {d:6.1f} m  it {v:6.1f} km/h  you {yv:6.1f} km/h  nose-at-you {aim:+.2f}  {role}{tds}")


if __name__ == "__main__":
    main()
