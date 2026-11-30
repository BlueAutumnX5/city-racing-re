r"""coptrack.py - one car's track against yours from a drive log, once a second (READ-ONLY, a file).
USAGE  coptrack.py log.jsonl car_hex [from_s] [to_s]"""
import json
import math
import sys

path, cid = sys.argv[1], int(sys.argv[2], 16)
t_from = float(sys.argv[3]) if len(sys.argv) > 3 else 0.0
t_to = float(sys.argv[4]) if len(sys.argv) > 4 else 1e9
last = -10.0
for line in open(path, encoding="utf-8"):
    r = json.loads(line)
    t = r["t"]
    if t < t_from or t > t_to or t - last < 0.5:
        continue
    you = r["you"]
    c = next((c for c in r["cars"] if c["id"] == cid), None)
    if not c:
        continue
    last = t
    dx, dz = you["x"] - c["x"], you["z"] - c["z"]
    d = math.hypot(dx, dz)
    aim = (dx * c["f"][0] + dz * c["f"][1]) / d if d > 0.1 else 1.0
    yaim = (-dx * you["f"][0] - dz * you["f"][1]) / d if d > 0.1 else 1.0   # you nose toward it
    td = c.get("td")
    tds = f"  td flags {td['flags']:4d} off {td['off']:+.1f} gap {td['gap']:7.1f} threat {td['threat']:#x}" if td else "  (no td)"
    print(f"{t:7.1f} s {d:6.1f} m  it {c['v']:6.1f} km/h nose-at-you {aim:+.2f} | you {you['v']:6.1f} km/h "
          f"you-at-it {yaim:+.2f}  {c['role']:7} state {c.get('st', '?')} (was {c.get('pst', '?')}){tds}  "
          f"pos {c['x']:.0f},{c['z']:.0f}")
