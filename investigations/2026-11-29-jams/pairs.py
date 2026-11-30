r"""pairs.py - READ-ONLY: how do two traffic cars end up NOSE TO NOSE (jams.py: many queue heads hold "body" for a car
1-5 m ahead at 150-180 degrees)? For every such pair (both standing, facing each other: heading difference > 150,
each within 8 m AHEAD of the other and within 2.5 m to its side), the 8 s before they met: each car's speed, flags
(D dodge, B brace, A going round, H hold + why 1 rule / 2 body, E escape, Y yield), its sideways target (td off, m,
+ = right; a go-round left = into the oncoming lane), its AI state, and how far it is to the side of the other's line.
Then how long the pair stood and how it ended (who moved first, how).

USAGE  pairs.py log.jsonl [max pairs]
"""
import json
import math
import sys
from collections import defaultdict

sys.path.insert(0, __file__.rsplit("\\", 1)[0])
from jams import load, flags_text, ahead, heading_diff  # noqa: E402


def main():
    path = sys.argv[1]
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else 25
    rows = load(path)
    by = [{c["id"]: c for c in r["cars"]} for r in rows]
    found = {}          # (a, b) -> first row index both standing nose to nose
    for k, r in enumerate(rows):
        st = [c for c in r["cars"] if c["role"] == "traffic" and abs(c["v"]) < 2.0]
        for i, a in enumerate(st):
            for b in st[i + 1:]:
                if heading_diff(a, b) < 150:
                    continue
                al1, sd1 = ahead(a, b)
                al2, sd2 = ahead(b, a)
                if 0 < al1 < 8 and 0 < al2 < 8 and abs(sd1) < 2.5 and abs(sd2) < 2.5:
                    key = (min(a["id"], b["id"]), max(a["id"], b["id"]))
                    if key not in found:
                        found[key] = k
    print(f"{len(found)} nose-to-nose pairs")
    kinds = defaultdict(int)
    for n, (key, k0) in enumerate(sorted(found.items(), key=lambda kv: kv[1])):
        t0 = rows[k0]["t"]
        # how long it lasted: until either moved > 2 m from where it stood
        a0, b0 = by[k0][key[0]], by[k0][key[1]]
        end, how = None, "out of the log circle"
        for k in range(k0, len(rows)):
            ca, cb = by[k].get(key[0]), by[k].get(key[1])
            if not ca or not cb:
                end = rows[k]["t"]
                break
            ma = math.hypot(ca["x"] - a0["x"], ca["z"] - a0["z"])
            mb = math.hypot(cb["x"] - b0["x"], cb["z"] - b0["z"])
            if ma > 2 or mb > 2:
                end = rows[k]["t"]
                who = ca if ma > mb else cb
                how = (f"{who['id']:08x} moved first ({flags_text(who.get('td'))}, {who['v']:.0f} km/h, "
                       f"st {who.get('st')})")
                break
        dur = (end - t0) if end else rows[-1]["t"] - t0
        # what each was doing in the 8 s before: a go-round (A) with a LEFT target = it was in the oncoming lane
        hist = []
        for cid in key:
            seen_a, min_off, max_off, seen_e, seen_d, st5 = False, 0.0, 0.0, False, False, False
            for k in range(k0, -1, -1):
                if t0 - rows[k]["t"] > 8:
                    break
                c = by[k].get(cid)
                if not c:
                    continue
                td = c.get("td")
                if td:
                    if td["flags"] & 4:
                        seen_a = True
                    if td["flags"] & 16:
                        seen_e = True
                    if td["flags"] & 1:
                        seen_d = True
                    min_off = min(min_off, td["off"])
                    max_off = max(max_off, td["off"])
                if c.get("st") == 5:
                    st5 = True
            hist.append((cid, seen_a, min_off, max_off, seen_e, seen_d, st5))
        tag = []
        for cid, sa, mn, mx, se, sd, s5 in hist:
            if sa and mn < -0.5:
                tag.append("around-left")
            elif sa:
                tag.append("around-right")
            elif sd:
                tag.append("dodge")
            elif se or s5:
                tag.append("escape/unstick")
            else:
                tag.append("own-lane")
        kinds[" + ".join(sorted(tag))] += 1
        if n < limit:
            print(f"\n  {t0:7.1f} s  {key[0]:08x} & {key[1]:08x} at {a0['x']:.0f},{a0['z']:.0f}  stood {dur:.0f} s; "
                  f"ended: {how}")
            for cid, sa, mn, mx, se, sd, s5 in hist:
                print(f"     {cid:08x} before: around {sa} (off {mn:+.1f}..{mx:+.1f}), dodge {sd}, escape {se}, "
                      f"stock unstick {s5}")
            # the approach: each car 6, 4, 2, 0 s before, its side of the other's line at the meeting
            for back in (6, 4, 2, 0):
                kk = k0
                while kk > 0 and t0 - rows[kk]["t"] < back:
                    kk -= 1
                line = []
                for cid, other in ((key[0], b0), (key[1], a0)):
                    c = by[kk].get(cid)
                    if not c:
                        line.append("   (not seen)")
                        continue
                    al, sd = ahead(other, c)
                    line.append(f"{c['v']:5.0f} km/h {flags_text(c.get('td')):5} off "
                                f"{(c.get('td') or {}).get('off', 0):+4.1f} st {c.get('st')} | {sd:+5.1f} m off the "
                                f"other's line")
                print(f"     -{back} s: " + "   //   ".join(line))
    print("\nHOW THEY GOT THERE (each car of each pair)")
    for k, v in sorted(kinds.items(), key=lambda kv: -kv[1]):
        print(f"  {v:3d}  {k}")


if __name__ == "__main__":
    main()
