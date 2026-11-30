r"""stuckspots.py - READ-ONLY: the debug recorder's STUCK / MOVED lines (a COPY of a Play log): every stuck spell (start,
length, place, height above the ground, road kind, AI state, role) and the spots where cars get stuck again and again
(10 m cells). Long spells (30 s+) are listed one by one; a car that never MOVED is counted to the end of the log.

USAGE  stuckspots.py <copy of the log>
"""
import math
import re
import sys
from collections import defaultdict

STUCK = re.compile(r"^(\S+) STUCK (\S+) (\S+) state (\d+)/(\d+) for \d+ s at (\S+) above ground (\S+) road (\S+)\s+(\d+) m")
MOVED = re.compile(r"^(\S+) MOVED (\S+) (\S+) after (\d+) s stuck at (\S+)")


def main():
    open_ = {}
    spells = []
    last_seen = {}
    t_end = 0.0
    for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
        m = STUCK.match(line)
        if m:
            t, cid, role, st, pst, at, above, road, dist = m.groups()
            x, y, z = (float(v) for v in at.split(","))
            open_[cid] = dict(t=float(t) - 5.0, id=cid, role=role, st=int(st), x=x, z=z, above=float(above), road=road,
                              dist=int(dist))
            continue
        m = MOVED.match(line)
        if m:
            t, cid, role, secs, at = m.groups()
            s = open_.pop(cid, None)
            if s:
                s["len"] = float(secs)
                s["end"] = "moved"
                spells.append(s)
            continue
        p = line.split()
        try:
            t_end = float(p[0])
        except (ValueError, IndexError):
            continue
        # the last time each car shows up in any line (CAR, AI, STATE): the recorder writes nothing when a far car is
        # removed (despawned), so a spell with no MOVED ends where the car was last seen
        if len(p) > 3 and p[1] in ("CAR", "STATE", "AI"):
            last_seen[p[3] if p[1] == "AI" else p[2]] = t_end
    for s in open_.values():
        last = last_seen.get(s["id"], s["t"] + 5.0)
        s["len"] = last - s["t"]
        s["end"] = "still stuck at the end" if t_end - last < 5 else f"last seen {last:.0f} s (removed / out of view)"
        spells.append(s)
    print(f"{len(spells)} stuck spells (5 s+), log ends {t_end:.0f} s")
    by_role = defaultdict(list)
    for s in spells:
        by_role[s["role"]].append(s["len"])
    for r, v in by_role.items():
        v.sort()
        print(f"  {r:8} {len(v):4d} spells, median {v[len(v) // 2]:.0f} s, 90% {v[int(len(v) * 0.9)]:.0f} s, "
              f"longest {v[-1]:.0f} s, 30 s+: {sum(1 for x in v if x >= 30)}, 60 s+: {sum(1 for x in v if x >= 60)}")
    ab = defaultdict(int)
    for s in spells:
        if s["len"] >= 30:
            k = "> 1.5 m (on something)" if s["above"] > 1.5 else "< 0.4 m (low / sunk)" if s["above"] < 0.4 else "normal"
            ab[k] += 1
    print("  30 s+ spells by height above ground: " + ", ".join(f"{k} {v}" for k, v in ab.items()))
    rd = defaultdict(int)
    for s in spells:
        if s["len"] >= 30:
            rd[s["road"].split("/")[0]] += 1
    print("  30 s+ spells by road kind (first number of 'road a/b'): " + ", ".join(f"{k}: {v}" for k, v in sorted(rd.items())))
    cells = defaultdict(list)
    for s in spells:
        cells[(round(s["x"] / 10) * 10, round(s["z"] / 10) * 10)].append(s)
    print("\nSPOTS where cars got stuck 4+ times (10 m cells)")
    for (cx, cz), v in sorted(cells.items(), key=lambda kv: -len(kv[1]))[:25]:
        if len(v) < 4:
            break
        tot = sum(s["len"] for s in v)
        print(f"  {cx:6d},{cz:6d}: {len(v):3d} spells, {tot:5.0f} s in all, longest {max(s['len'] for s in v):4.0f} s, "
              f"above ground {min(s['above'] for s in v):.1f}..{max(s['above'] for s in v):.1f}, roads "
              f"{sorted(set(s['road'] for s in v))[:4]}")
    print("\nLONG SPELLS (60 s+)")
    for s in sorted(spells, key=lambda s: -s["len"])[:40]:
        if s["len"] < 60:
            break
        print(f"  {s['t']:7.0f} s  {s['role']:7} {s['id']} {s['len']:5.0f} s  at {s['x']:.0f},{s['z']:.0f}  above ground "
              f"{s['above']:.1f}  road {s['road']}  state {s['st']}  {s['dist']} m from you; {s['end']}")


if __name__ == "__main__":
    main()
