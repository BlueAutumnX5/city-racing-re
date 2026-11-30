r"""jams.py - READ-ONLY study of traffic jams in a drive log (re-tools\drivelog.py, 2026-11-29 player night).

The player's 46 bookmarks (0 = anything, 9 = made way though far off, 8 = traffic jam; keys sometimes mixed, so
every bookmark is classified from the data, not from its key) + a census of every jam in the whole drive.

For each STANDING traffic car (< 2 km/h) it finds its LEADER: the nearest car ahead of it in its lane (along its
heading 0..25 m, within 2.0 m to the side). A car with no leader is the HEAD of its queue; the head says why the queue
stands:
  wreck     the head's AI state is 0 (wrecked) or it is a parked / dead car that never moves
  cop/racer/you   a non-traffic car stands in the lane
  giveway   the head holds by the RULES (flags H1: giving way at a crossing)
  body      the head holds for a BODY (H2) not in its lane: a car across its path (a knot)
  wedged    the head wants to go (no hold flag) but does not move: pushed against a car / kerb / wall
  escape    the head is in the escape planner (E) or the stock unstick state 5
Each standing car also gets how long it has stood (s) and whether the flags say it is going round (A).

USAGE  jams.py [log.jsonl]   (default: the newest drive log)   -> prints; jams_report.txt beside this script
"""
import glob
import json
import math
import os
import sys
from collections import defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
STAND_KMH = 2.0
LEAD_ALONG = 25.0
LEAD_SIDE = 2.0


def flags_text(td):
    if not td:
        return "?"
    f = td["flags"]
    # T/P/O/R: the 2026-11-29 rules (turning around, passing a dead queue, backing out of the way, rocking out)
    s = "".join(c for b, c in [(1, "D"), (2, "B"), (4, "A"), (8, "H"), (16, "E"), (64, "Y"), (128, "T"), (1 << 16, "P"),
                               (1 << 17, "O"), (1 << 18, "R")] if f & b)
    why = (f >> 8) & 0xFF
    if f & 8 and why:
        s += str(why)
    return s or "-"


def load(path):
    rows = []
    for line in open(path, encoding="utf-8"):
        if not line.strip():
            continue
        r = json.loads(line)
        # a td entry is fresh only if its clock is within 0.5 s of the newest one in this sample (a car that left
        # traffic, or a recycled address, keeps an old entry)
        ms = [c["td"]["ms"] for c in r["cars"] if c.get("td")]
        top = max(ms) if ms else 0
        for c in r["cars"]:
            td = c.get("td")
            if td and top - td["ms"] > 500:
                c["td"] = None
        rows.append(r)
    return rows


def stood_times(rows):
    """per row: {car id: seconds it has stood (< STAND_KMH, moved < 1.5 m) up to this row}"""
    since = {}
    anchor = {}
    out = []
    for r in rows:
        t = r["t"]
        cur = {}
        seen = set()
        for c in r["cars"]:
            cid = c["id"]
            seen.add(cid)
            if abs(c["v"]) < STAND_KMH:
                a = anchor.get(cid)
                if a is None or math.hypot(c["x"] - a[0], c["z"] - a[1]) > 1.5:
                    anchor[cid] = (c["x"], c["z"])
                    since[cid] = t
                cur[cid] = t - since[cid]
            else:
                anchor.pop(cid, None)
                since.pop(cid, None)
        for cid in list(since):
            if cid not in seen:          # out of the 150 m log circle: forget (it may be back later, standing anew)
                since.pop(cid)
                anchor.pop(cid, None)
        out.append(cur)
    return out


def ahead(c, o):
    fx, fz = c["f"]
    n = math.hypot(fx, fz) or 1.0
    fx, fz = fx / n, fz / n
    dx, dz = o["x"] - c["x"], o["z"] - c["z"]
    return dx * fx + dz * fz, dx * fz - dz * fx      # along, side (+ = to its right)


def heading_diff(a, b):
    fa = math.atan2(a["f"][0], a["f"][1])
    fb = math.atan2(b["f"][0], b["f"][1])
    d = abs(math.degrees(fa - fb)) % 360
    return 360 - d if d > 180 else d


def leader(c, others):
    best = None
    for o in others:
        if o["id"] == c["id"]:
            continue
        al, sd = ahead(c, o)
        if 0.5 < al < LEAD_ALONG and abs(sd) < LEAD_SIDE and (best is None or al < best[0]):
            best = (al, o)
    return best


def head_kind(h, stood, others):
    """why the head of a queue stands"""
    td = h.get("td")
    ft = flags_text(td)
    if h["role"] != "traffic":
        return h["role"] if h["role"] != "police" else "cop", ""
    if h.get("st") == 0:
        return "wreck", "state 0"
    if h.get("st") == 5 or (td and td["flags"] & 16):
        return "escape", f"st {h.get('st')} {ft}"
    if td and td["flags"] & 8:
        why = (td["flags"] >> 8) & 0xFF
        # what it holds for: the nearest car within 15 m ahead, any side (a crossing car / a car across its path)
        near = None
        for o in others:
            if o["id"] == h["id"]:
                continue
            al, sd = ahead(h, o)
            if 0 < al < 15 and abs(sd) < 6:
                d = math.hypot(al, sd)
                if near is None or d < near[0]:
                    near = (d, o, al, sd)
        what = ""
        if near:
            d, o, al, sd = near
            what = (f"for {o['role']} {o['id']:08x} {al:.0f} m ahead {sd:+.1f} m side, angle {heading_diff(h, o):.0f}, "
                    f"{o['v']:.0f} km/h, stood {stood.get(o['id'], 0):.0f} s, {flags_text(o.get('td'))}")
        return ("giveway" if why == 1 else "body" if why == 2 else "hold?"), what
    if td is None:
        return "no-td", f"st {h.get('st')}"
    gap = td["gap"]
    return "wedged", f"flags {ft} gap {gap:.0f}"


def scene(rows, k, stood, radius=150.0, out=print):
    r = rows[k]
    you = r["you"]
    cars = r["cars"] + [dict(you, role="you", st=-1, pst=-1, td=None)]
    st = stood[k]
    standing = [c for c in r["cars"] if c["role"] == "traffic" and abs(c["v"]) < STAND_KMH
                and math.hypot(c["x"] - you["x"], c["z"] - you["z"]) < radius]
    long_ = [c for c in standing if st.get(c["id"], 0) >= 10]
    out(f"    standing traffic within {radius:.0f} m: {len(standing)} ({len(long_)} for 10 s+)")
    # queues: follow leaders to the head
    lead = {}
    for c in standing:
        L = leader(c, cars)
        lead[c["id"]] = L
    heads = defaultdict(list)
    for c in standing:
        x, chain, guard = c, [c], 0
        while guard < 40:
            L = lead.get(x["id"])
            if L is None:
                if x["id"] not in lead:          # a moving or non-traffic leader ends the chain
                    pass
                break
            nxt = L[1]
            if nxt["id"] in [y["id"] for y in chain]:
                chain.append(nxt)
                break
            chain.append(nxt)
            if nxt["id"] not in lead:            # the leader is moving / not traffic / outside the circle
                break
            x = nxt
            guard += 1
        heads[chain[-1]["id"]].append(c)
    by_id = {c["id"]: c for c in cars}
    groups = sorted(heads.items(), key=lambda kv: -len(kv[1]))
    for hid, members in groups:
        h = by_id[hid]
        if len(members) < 2 and st.get(hid, 0) < 10:
            continue
        kind, what = head_kind(h, st, cars) if abs(h["v"]) < STAND_KMH or h["role"] != "traffic" else ("moving", f"{h['v']:.0f} km/h")
        dist = math.hypot(h["x"] - you["x"], h["z"] - you["z"])
        mx = max(st.get(m["id"], 0) for m in members)
        flg = defaultdict(int)
        for m in members:
            flg[flags_text(m.get("td"))] += 1
        fl = " ".join(f"{k}x{v}" for k, v in sorted(flg.items(), key=lambda kv: -kv[1]))
        out(f"      queue of {len(members):2d} behind {h['role']} {hid:08x} ({kind}) at {h['x']:.0f},{h['z']:.0f}  "
            f"{dist:.0f} m from you, head stood {st.get(hid, 0):.0f} s, longest {mx:.0f} s; flags {fl}")
        if what:
            out(f"         head: {what}")


def census(rows, stood, out=print):
    """every 15 s: clusters of traffic standing 10 s+ (within 30 m of each other, 4+ cars) anywhere in the log circle"""
    out("\nJAM CENSUS (every 15 s: 4+ traffic cars standing 10 s+ within 30 m of each other)")
    last = -1e9
    sites = defaultdict(list)       # rounded (x, z) of the cluster centre -> [(t, size, longest)]
    for k, r in enumerate(rows):
        if r["t"] - last < 15:
            continue
        last = r["t"]
        st = stood[k]
        pts = [c for c in r["cars"] if c["role"] == "traffic" and st.get(c["id"], 0) >= 10]
        used = set()
        for c in pts:
            if c["id"] in used:
                continue
            grp, todo = [], [c]
            while todo:
                x = todo.pop()
                if x["id"] in used:
                    continue
                used.add(x["id"])
                grp.append(x)
                todo.extend(o for o in pts if o["id"] not in used and math.hypot(o["x"] - x["x"], o["z"] - x["z"]) < 30)
            if len(grp) >= 4:
                cx = sum(g["x"] for g in grp) / len(grp)
                cz = sum(g["z"] for g in grp) / len(grp)
                key = (round(cx / 50) * 50, round(cz / 50) * 50)
                sites[key].append((r["t"], len(grp), max(st.get(g["id"], 0) for g in grp)))
    for key, v in sorted(sites.items(), key=lambda kv: -max(x[1] for x in kv[1])):
        out(f"  near {key[0]:5d},{key[1]:5d}: seen {len(v):3d} times, {v[0][0]:.0f}..{v[-1][0]:.0f} s, biggest "
            f"{max(x[1] for x in v)} cars, longest standing {max(x[2] for x in v):.0f} s")


def main():
    if len(sys.argv) > 1:
        path = sys.argv[1]
    else:
        path = sorted(glob.glob(os.path.join(ROOT, "investigations", "drivelogs", "drivelog_*.jsonl")))[-1]
    rows = load(path)
    stood = stood_times(rows)
    lines = []

    def out(s=""):
        print(s)
        lines.append(s)
    out(f"{os.path.basename(path)}: {rows[-1]['t']:.0f} s, {len(rows)} samples")
    out("\nBOOKMARKS (each at the moment of the key press)")
    for k, r in enumerate(rows):
        keys = [n for n, on in (("0", r["mark"]), ("9", r.get("mark9")), ("8", r.get("mark8"))) if on]
        if not keys:
            continue
        you = r["you"]
        out(f"  --- {r['t']:7.1f} s  key {'+'.join(keys)}  you {you['v']:.0f} km/h at {you['x']:.0f},{you['z']:.0f}")
        scene(rows, k, stood, out=out)
    census(rows, stood, out=out)
    name = os.path.splitext(os.path.basename(path))[0]
    with open(os.path.join(HERE, f"jams_{name}.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
