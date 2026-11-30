r"""copnear.py - from a drive log: at each 0/9 bookmark, and over the whole log once every 5 s, the police cars within
150 m (distance, speed, nose-at-you, state if logged). READ-ONLY (a file).  USAGE  copnear.py log.jsonl [every_s]"""
import json
import math
import sys

path = sys.argv[1]
every = float(sys.argv[2]) if len(sys.argv) > 2 else 5.0
last = -1e9
prev_key = None
for line in open(path, encoding="utf-8"):
    r = json.loads(line)
    you = r["you"]
    key = (you["x"], you["z"], you["v"])
    frozen = key == prev_key
    prev_key = key
    mark = r.get("mark") or r.get("mark9")
    if not mark and (r["t"] - last < every or frozen):
        continue
    last = r["t"]
    cops = []
    for c in r["cars"]:
        if c["role"] != "police":
            continue
        dx, dz = you["x"] - c["x"], you["z"] - c["z"]
        d = math.hypot(dx, dz)
        aim = (dx * c["f"][0] + dz * c["f"][1]) / d if d > 0.1 else 1.0
        cops.append((d, c["id"], c["v"], aim, c.get("st"), c.get("pst")))
    cops.sort()
    tag = " <== BOOKMARK " + ("9" if r.get("mark9") else "0") if mark else ""
    s = "  ".join(f"{cid:#x} {d:5.1f}m {v:5.1f}km/h aim{aim:+.2f}" + (f" st{st}/{pst}" if st is not None else "")
                  for d, cid, v, aim, st, pst in cops[:3])
    print(f"{r['t']:7.1f} s you {you['v']:6.1f} km/h at {you['x']:.0f},{you['z']:.0f} | {s or '-'}{tag}")
