r"""racerline.py file.jsonl [step_s] - every racer (and you) every step seconds: position, speed, lateral offset from its
route, bend; plus traffic stuck far off route (|lat| > 10, |v| < 2) counted per sample."""
import json
import sys

fn = sys.argv[1]
step = float(sys.argv[2]) if len(sys.argv) > 2 else 10.0
nxt = None
for line in open(fn, encoding="utf-8"):
    try:
        d = json.loads(line)
    except ValueError:
        continue
    if "cars" not in d:
        continue
    if nxt is None:
        nxt = d["t"]
    if d["t"] < nxt:
        continue
    nxt = d["t"] + step
    rs = [c for c in d["cars"] if c["role"] == "racer"]
    stuck = sum(1 for c in d["cars"] if c["role"] == "traffic" and abs(c["lat"]) > 10 and abs(c["v"]) < 2)
    ntr = sum(1 for c in d["cars"] if c["role"] == "traffic")
    you = d.get("you", [0, 0])
    print(f"t {d['t']:6.0f} you ({you[0]:7.1f},{you[1]:7.1f})  traffic stuck-far {stuck}/{ntr}  | " + "  ".join(
        f"[{c['x']:.0f},{c['z']:.0f} v{c['v']:.0f} lat{c['lat']:.1f} st{c['st']}]" for c in rs))
