r"""sunkspots.py - READ-ONLY: where cars stand LOWER (or higher) on the ground than a car on a good road, from a Play log
COPY. A moving car's body sits 0.7-0.8 m above the game's height map (the debug recorder's "above ground"). A car stuck
at 0.55 m or less has sunk in: a dip / hole / step in the ground or the road (the World Editor's bumpy spots) that the
wheels cannot climb out of. Prints the "above ground" of moving cars (the normal), then every 10 m cell where a stuck
car sat that low (or 1.4..3 m high = on a kerb / object / another car, bridges excluded: road kind 0 or > 3 m), with
how many cars and for how long.  USAGE  sunkspots.py <copy of the log>"""
import re
import sys
from collections import defaultdict

CAR = re.compile(r"^(\S+) CAR (\S+) (\S+) state \S+ (-?\d+) km/h \d+ m at (\S+) above ground (\S+) road (\S+)")
STUCK = re.compile(r"^(\S+) STUCK (\S+) (\S+) state \S+ for \d+ s at (\S+) above ground (\S+) road (\S+)")
MOVED = re.compile(r"^(\S+) MOVED (\S+) (\S+) after (\d+) s stuck")


def main():
    moving = []
    low, high = defaultdict(list), defaultdict(list)
    open_ = {}
    for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
        m = CAR.match(line)
        if m:
            t, cid, role, kmh, at, above, road = m.groups()
            if role == "traffic" and abs(int(kmh)) > 20:
                try:
                    moving.append(float(above))
                except ValueError:
                    pass
            continue
        m = STUCK.match(line)
        if m:
            t, cid, role, at, above, road = m.groups()
            x, y, z = (float(v) for v in at.split(","))
            open_[cid] = (float(t), x, z, float(above), road)
            continue
        m = MOVED.match(line)
        if m:
            t, cid, role, secs = m.groups()
            s = open_.pop(cid, None)
            if not s:
                continue
            t0, x, z, above, road = s
            key = (round(x / 10) * 10, round(z / 10) * 10)
            if above <= 0.55:
                low[key].append((t0, int(secs), above, road))
            elif 1.4 <= above <= 3.0:
                high[key].append((t0, int(secs), above, road))
    moving.sort()
    n = len(moving)
    print(f"moving traffic (> 20 km/h) above ground: n {n}, p5 {moving[n // 20]:.2f}, p50 {moving[n // 2]:.2f}, "
          f"p95 {moving[n * 19 // 20]:.2f} m")
    for name, cells in (("SUNK (stuck at <= 0.55 m above the ground map)", low),
                        ("PERCHED (stuck at 1.4..3 m: on a kerb / object / car)", high)):
        print(f"\n{name}: {sum(len(v) for v in cells.values())} stuck spells in {len(cells)} cells (spells that ended "
              f"in MOVED only)")
        for (cx, cz), v in sorted(cells.items(), key=lambda kv: -sum(s[1] for s in kv[1]))[:20]:
            print(f"  {cx:6d},{cz:6d}: {len(v):2d} cars, {sum(s[1] for s in v):5d} s stuck in all, longest "
                  f"{max(s[1] for s in v):4d} s, above ground {min(s[2] for s in v):.1f}..{max(s[2] for s in v):.1f}, "
                  f"road {sorted(set(s[3] for s in v))[:3]}")


if __name__ == "__main__":
    main()
