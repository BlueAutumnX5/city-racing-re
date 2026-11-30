r"""departures.py file.jsonl [...] - READ the hairwatch log: every time a RACER leaves its route (|lat| < 3 m, then > 15 m
within 4 s) -> time, place, speed just before, the bend there, which side (outside = overshoot, inside = cut), and whether
it came back (|lat| < 3 again later). Counts per racer-minute so runs of different length compare."""
import json
import sys

for fn in sys.argv[1:]:
    hist = {}          # id -> list of (t, x, z, v, lat, bend, inside)
    for line in open(fn, encoding="utf-8"):
        try:
            d = json.loads(line)
        except ValueError:
            continue
        for c in d.get("cars", []):
            if c["role"] == "racer":
                hist.setdefault(c["id"], []).append((d["t"], c["x"], c["z"], c["v"], c["lat"], c["bend"], c["inside"]))
    minutes = 0.0
    ev = []
    for cid, h in hist.items():
        minutes += (h[-1][0] - h[0][0]) / 60 if len(h) > 1 else 0
        i = 0
        while i < len(h):
            if abs(h[i][4]) < 3:
                j = i + 1
                while j < len(h) and h[j][0] - h[i][0] <= 4 and abs(h[j][4]) <= 15:
                    j += 1
                if j < len(h) and h[j][0] - h[i][0] <= 4 and abs(h[j][4]) > 15:
                    # last on-route sample before leaving
                    k = max(x for x in range(i, j) if abs(h[x][4]) < 3)
                    vmax = max(abs(s[3]) for s in h[max(0, k - 10):k + 1])
                    bmax = max(h[max(0, k - 10):k + 1], key=lambda s: abs(s[5]))[5]
                    side = "OUTSIDE" if h[j][6] < 0 else "inside"
                    back = next((s[0] - h[j][0] for s in h[j:] if abs(s[4]) < 3), None)
                    ev.append((h[k][0], cid, h[k][1], h[k][2], h[k][3], vmax, bmax, side, h[j][4], back))
                    i = j
                    continue
            i += 1
    ev.sort()
    print(f"== {fn}: {len(hist)} racers, {minutes:.1f} racer-minutes, {len(ev)} departures = "
          f"{len(ev) / minutes if minutes else 0:.2f} per racer-minute; outside {sum(e[7] == 'OUTSIDE' for e in ev)}, "
          f"inside {sum(e[7] == 'inside' for e in ev)}; never back {sum(e[9] is None for e in ev)}")
    for t, cid, x, z, v, vmax, b, side, lat, back in ev:
        print(f"  t {t:6.1f} racer {cid:#x} at ({x:7.1f},{z:7.1f}) v {v:5.0f} (max {vmax:4.0f}) km/h bend {b:6.1f} deg"
              f"  -> {side:7} lat {lat:6.1f}  back after {'never' if back is None else f'{back:.0f} s'}")
