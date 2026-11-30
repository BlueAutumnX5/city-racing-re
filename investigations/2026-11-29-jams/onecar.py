r"""onecar.py - READ-ONLY: one car's story in a drive log, every N s: speed, height, heading, AI state, flags, gap,
sideways target, how far it moved since the last line, and the 3 nearest cars (distance, where: ahead/side in its
frame, heading difference, their speed + flags).  USAGE  onecar.py log.jsonl <car hex> [every_s=2] [from_s] [to_s]"""
import math
import sys

sys.path.insert(0, __file__.rsplit("\\", 1)[0])
from jams import load, flags_text, ahead, heading_diff  # noqa: E402


def main():
    path, cid = sys.argv[1], int(sys.argv[2], 16)
    every = float(sys.argv[3]) if len(sys.argv) > 3 else 2.0
    t0 = float(sys.argv[4]) if len(sys.argv) > 4 else 0.0
    t1 = float(sys.argv[5]) if len(sys.argv) > 5 else 1e9
    rows = load(path)
    last_t, last_p = -1e9, None
    for r in rows:
        if not t0 <= r["t"] <= t1 or r["t"] - last_t < every:
            continue
        c = next((x for x in r["cars"] if x["id"] == cid), None)
        if not c:
            continue
        last_t = r["t"]
        mv = math.hypot(c["x"] - last_p[0], c["z"] - last_p[1]) if last_p else 0.0
        last_p = (c["x"], c["z"])
        td = c.get("td") or {}
        others = sorted((o for o in r["cars"] + [dict(r["you"], role="you")] if o["id"] != cid),
                        key=lambda o: math.hypot(o["x"] - c["x"], o["z"] - c["z"]))[:3]
        near = []
        for o in others:
            al, sd = ahead(c, o)
            near.append(f"{o['role'][:3]} {o['id'] & 0xFFFFFF:06x} {al:+5.1f}/{sd:+5.1f} {heading_diff(c, o):3.0f}d "
                        f"{o['v']:4.0f} {flags_text(o.get('td')) if o['role'] != 'you' else ''}")
        print(f"{r['t']:7.1f} {c['role'][:4]} v {c['v']:5.1f} y {c['y']:6.2f} f {c['f'][0]:+.2f},{c['f'][1]:+.2f} "
              f"st {c.get('st')}/{c.get('pst')} {flags_text(c.get('td')):5} gap {td.get('gap', 0):6.1f} off "
              f"{td.get('off', 0):+4.1f} moved {mv:4.1f} | " + " | ".join(near))


if __name__ == "__main__":
    main()
