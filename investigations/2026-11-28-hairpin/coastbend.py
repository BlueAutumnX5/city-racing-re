r"""coastbend.py - READ ONLY. The racers that drove into the sea (hairwatch 16:51 run, t 441 / 475: straight on at
(-995, 177) at 160-185 km/h). Reads a live racer's race route (all points) -> racer_route_<n>.json, then around the
spot: heights (a crest?), heading change, and what the hairpins code would do there (the Python mirrors of
racer_trim / plan_speed from hairpindllcheck.py) next to the stock brain's own speed rule."""
import json
import math
import os
import struct
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
sys.path.insert(0, os.path.join(WORK, "re-tools"))
from livewatch import Proc, find_pid  # noqa: E402
from hairpindllcheck import trim_mirror, plan_mirror  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
PLAYER, MGR, CL_LIST = 0x012D0C88, 0x02649368, 0x02711000 + 0x153000
SPOT = (-995.0, 177.0)

if len(sys.argv) > 1:
    route = [tuple(p) for p in json.load(open(sys.argv[1]))]
else:
    p = Proc(find_pid())
    me = p.u32(PLAYER)
    try:
        lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
    except OSError:
        lst = MGR + 0x28
    route = None
    for i in range(min(p.u32(MGR + 0x128), 1024)):
        c = p.u32(lst + 4 * i)
        if not c or c == me or p.u32(c + 0xC8C) & 0xFF != 1:
            continue
        cnt = p.u32(c + 0x7F44)
        if 100 <= cnt <= 4000:
            raw = p.read(c + 0x1ECC, 12 * cnt)
            route = [struct.unpack_from("<3f", raw, 12 * k) for k in range(cnt)]
            break
    if not route:
        raise SystemExit("no racer with a race route right now")
    fn = os.path.join(HERE, f"racer_route_{len(route)}.json")
    json.dump([list(r) for r in route], open(fn, "w"))
    print("saved", fn)

xz = [(r[0], r[2]) for r in route]
k0 = min(range(len(xz)), key=lambda k: math.dist(xz[k], SPOT))
print(f"route {len(route)} points; nearest to the spot: #{k0} {xz[k0]} {math.dist(xz[k0], SPOT):.1f} m away")


def hd(a, b):
    return math.degrees(math.atan2(b[0] - a[0], b[1] - a[1]))


print(" idx       x        y        z   step  heading  turn  slope%")
for k in range(max(1, k0 - 25), min(len(route) - 1, k0 + 15)):
    a, b, c = route[k - 1], route[k], route[k + 1]
    step = math.dist(xz[k], xz[k + 1])
    t = (hd(xz[k], xz[k + 1]) - hd(xz[k - 1], xz[k]) + 180) % 360 - 180
    slope = 100 * (c[1] - b[1]) / step if step > 1e-6 else 0
    print(f"{k:5} {b[0]:8.1f} {b[1]:7.2f} {b[2]:8.1f} {step:5.1f} {hd(xz[k], xz[k + 1]):8.1f} {t:5.1f} {slope:6.1f}"
          + ("   <== spot" if k == k0 else ""))

print("\nwhat the hairpins code does on the approach (car ON the route at each point, brain aim = route[tgt+4]):")
for tgt in range(max(1, k0 - 12), min(len(xz) - 6, k0 + 6)):
    pos = xz[tgt - 1]
    aim = xz[tgt + 4]
    tr = trim_mirror(pos, xz, tgt, aim)
    pl = plan_mirror(pos, xz, tgt)
    print(f"  target #{tgt}: trim {'none (stock aim)' if tr is None else f'to {math.dist(pos, tr):.1f} m (stock {math.dist(pos, aim):.1f} m)'}"
          f"   plan {'none' if pl == float('inf') else f'{pl:.0f} km/h'}")
