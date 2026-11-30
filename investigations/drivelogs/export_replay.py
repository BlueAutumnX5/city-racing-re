r"""export_replay.py - a drive log's bookmarks as REPLAY cases for crdrive's traffic sim (traffic_tests.rs replay_bookmarks)
and the player's height map (the game's own ground for side_clear), 2026-11-22.

    export_replay.py <drivelog.jsonl> <out.txt> <altitude.bin>

Per bookmark: the HIT = the largest drop of your speed in the 4 s before it, the hit car = the one nearest you then.
The window starts 5 s before the hit. Written (times from the window's start, positions x z, heading fx fz, speed km/h
signed as the game has it, height y):
  CASE <n> <bookmark t> <hit t> <hit car id> <your id>
  T t x z fx fz v y            the hit car (the smart car the sim drives), up to the hit
  P t x z fx fz v y            you, up to 0.1 s before the hit (the sim runs you on straight after)
  O id role t x z fx fz v y    every other car that came within 70 m of the hit car, up to the hit
  END"""
import json
import math
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402

log, out, alt_out = sys.argv[1], sys.argv[2], sys.argv[3]
recs = [json.loads(x) for x in open(log, encoding="utf-8") if x.startswith("{")]
ROLE = {"you": 0, "racer": 1, "police": 2, "traffic": 3}
lines = []
for n, mi in enumerate(i for i, r in enumerate(recs) if r["mark"]):
    t_mark = recs[mi]["t"]
    lo = next(i for i in range(mi, -1, -1) if recs[i]["t"] <= t_mark - 4.0 or i == 0)
    drop, hit = 0.0, lo
    for i in range(lo + 1, mi + 1):
        dv = abs(recs[i - 1]["you"]["v"]) - abs(recs[i]["you"]["v"])
        if dv > drop:
            drop, hit = dv, i
    me = recs[hit]["you"]
    hc = min(recs[hit]["cars"], key=lambda c: math.hypot(c["x"] - me["x"], c["z"] - me["z"]))
    t_hit = recs[hit]["t"]
    w0 = next(i for i in range(hit, -1, -1) if recs[i]["t"] <= t_hit - 5.0 or i == 0)
    ts = recs[w0]["t"]
    lines.append(f"CASE {n} {t_mark - ts:.2f} {t_hit - ts:.2f} {hc['id']} {me['id']}")
    others = {}
    for i in range(w0, hit + 1):
        r = recs[i]
        t = r["t"] - ts
        c = next((c for c in r["cars"] if c["id"] == hc["id"]), None)
        if c:
            lines.append(f"T {t:.3f} {c['x']} {c['z']} {c['f'][0]} {c['f'][1]} {c['v']} {c['y']}")
            for o in r["cars"]:
                if o["id"] != hc["id"] and math.hypot(o["x"] - c["x"], o["z"] - c["z"]) < 70.0:
                    others.setdefault(o["id"], o["role"])
        y = r["you"]
        if r["t"] <= t_hit - 0.1 + 1e-6:
            lines.append(f"P {t:.3f} {y['x']} {y['z']} {y['f'][0]} {y['f'][1]} {y['v']} {y['y']}")
    for oid, role in others.items():
        for i in range(w0, hit + 1):
            r = recs[i]
            o = next((o for o in r["cars"] if o["id"] == oid), None)
            if o:
                lines.append(f"O {oid} {ROLE.get(role, 3)} {r['t'] - ts:.3f} {o['x']} {o['z']} {o['f'][0]} {o['f'][1]} {o['v']} {o['y']}")
    lines.append("END")
    print(f"case {n}: bookmark {t_mark:.1f} s, hit {t_hit:.1f} s (your speed -{drop:.0f} km/h), hit car {hc['id']:#x}, "
          f"{len(others)} other cars")
open(out, "w", encoding="utf-8").write("\n".join(lines) + "\n")
e, _, p, _ = crpak.load_archive(r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data", "World")
alt = {nm: pl for (nm, _, _), pl in zip(e, p)}["Data/Landscape/AltitudeMap.dat"]
assert len(alt) == 600 * 600 * 4
open(alt_out, "wb").write(alt)
print(out, alt_out)
