"""Route history under the long bridge: every routes backup vs factory, cells near the deck, their Y vs deck, links."""
import sys, os, json, struct, math
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common, objs

BASE = 0x01967A20
N = 600
OUT = os.path.dirname(os.path.abspath(__file__))
EDITS = r"D:\Projects Overflow\City Racing Editor\Edits"
WE = r"D:\Projects Overflow\City Racing Work\World edits"

br = json.load(open(os.path.join(common.OUT, "bridges.json")))
long_b = [b for b in br if "04197" in b["name"]][0]
fr = objs.frame(long_b["P"], long_b["O"])
P = long_b["P"]


def local(x, y, z):
    r, up, f = fr
    q = [x - P[0], y - P[1], z - P[2]]
    return (sum(r[k] * q[k] for k in range(3)), sum(up[k] * q[k] for k in range(3)), sum(f[k] * q[k] for k in range(3)))


def deck_y(x, z):
    # iterate as bridgetool Floor::over
    y = P[1]
    out = None
    for _ in range(2):
        lx, ly, lz = local(x, y, z)
        if abs(lx) > long_b["half"] or lz < long_b["z0"] or lz > long_b["z1"]:
            return None
        w = objs.to_world(fr, P, [lx, objs.deck_at(long_b, lz), lz])
        y = w[1]
        out = y
    return out


def load_gr(path):
    b = open(path, "rb").read()
    return b[:N * N * 48]


def rec(g, i):
    return g[i * 48:(i + 1) * 48]


def dec(r):
    kind = struct.unpack_from("<I", r, 0)[0]
    x, y, z = struct.unpack_from("<3f", r, 4)
    links = struct.unpack_from("<4I", r, 0x10)
    deg = r[0x20]
    return kind, (x, y, z), [((p - BASE) // 48) for p in links[:min(deg, 4)]], deg, r[0x21], r[0x22]


fact = common.pmap(common.ST, "World")["Data/Landscape/GlobalRoute.dat"]
cur = common.pmap(common.ED, "World")["Data/Landscape/GlobalRoute.dat"]
states = [("factory", fact)]
for n in (5, 4, 3, 2, 1):
    p = os.path.join(EDITS, f"routes-backup-{n}.bin")
    states.append((f"backup-{n} {os.path.getmtime(p):.0f}", load_gr(p)))
states.append(("applied", load_gr(os.path.join(WE, "routes-applied.bin"))))
states.append(("editor-now", cur))

C0, C1, R0, R1 = 550, 570, 95, 215
lines = []
for name, g in states:
    lines.append(f"===== {name}")
    n3 = 0
    rows = []
    for r_ in range(R0, R1):
        for c in range(C0, C1):
            i = r_ * N + c
            k, p, ln, deg, way, lane = dec(rec(g, i))
            fk = dec(rec(fact, i))[0]
            if k != 3:
                continue
            if rec(g, i) == rec(fact, i):
                continue
            d = deck_y(p[0], p[2])
            n3 += 1
            lk = []
            for j in ln:
                jc, jr = j % N, j // N
                jk, jp, *_ = dec(rec(g, j))
                dist = math.dist(p, jp)
                lk.append(f"({jc},{jr}) y{jp[1]:.1f} d{dist:.1f}")
            ds = f"deck {d:.2f} off {p[1]-d:+.2f}" if d is not None else "off-deck"
            rows.append(f"  ({c},{r_}) was{fk} y{p[1]:6.2f} {ds} lane{lane} deg{deg} -> " + "; ".join(lk))
    lines.append(f"  changed kind-3 cells in box: {n3}")
    lines.extend(rows)
open(os.path.join(OUT, "b1_history.txt"), "w").write("\n".join(lines))
print("\n".join(l for l in lines if l.startswith("=") or "changed" in l))
