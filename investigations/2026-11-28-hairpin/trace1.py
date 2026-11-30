r"""trace1.py file.jsonl id t0 t1 [step] - one car's samples (and you) between t0 and t1."""
import json
import sys

fn, cid, t0, t1 = sys.argv[1], int(sys.argv[2], 0), float(sys.argv[3]), float(sys.argv[4])
step = float(sys.argv[5]) if len(sys.argv) > 5 else 0.5
nxt = t0
for line in open(fn, encoding="utf-8"):
    try:
        d = json.loads(line)
    except ValueError:
        continue
    if not t0 <= d.get("t", -1) <= t1 or d["t"] < nxt:
        continue
    c = next((c for c in d.get("cars", []) if c["id"] == cid), None)
    nxt = d["t"] + step
    you = d.get("you", [0, 0])
    if c:
        print(f"t {d['t']:6.1f} ({c['x']:7.1f},{c['z']:7.1f}) v {c['v']:6.1f} lat {c['lat']:7.2f} bend {c['bend']:6.1f} "
              f"st {c['st']}  | you ({you[0]:.0f},{you[1]:.0f})")
    else:
        print(f"t {d['t']:6.1f} (not listed)  | you ({you[0]:.0f},{you[1]:.0f})")
