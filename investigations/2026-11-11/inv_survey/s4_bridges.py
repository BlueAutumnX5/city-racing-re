from array import array
from objs import *

wm = pmap(ED, "World")
H = array("f"); H.frombytes(wm["Data/Landscape/AltitudeMap.dat"])
H0 = array("f"); H0.frombytes(pmap(ST, "World")["Data/Landscape/AltitudeMap.dat"])
S = 600


def height(h, x, z):
    fx = min(max((x + 1200) / 4, 0), 598.999); fz = min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz); u_, v = fx - c, fz - r
    at = lambda rr, cc: h[rr * S + cc]
    a = at(r, c) * (1 - u_) + at(r, c + 1) * u_
    b = at(r + 1, c) * (1 - u_) + at(r + 1, c + 1) * u_
    return a * (1 - v) + b * v


el, em = lists(ED)
placed = [(p, o) for p, objs_ in el.items() for o in objs_ if "/Bridges/Custom/" in o[0]]
customs = sorted(n for n in em if n.startswith("Data/Static/Bridges/Custom/") and n.endswith(".obj"))
print("custom bridge descriptions in Objects.pak:", len(customs), " placed in a list:", len(placed))
used = {o[0] for _, o in placed}
print("unplaced (orphan) descriptions:", [n.split("/")[-1] for n in customs if n not in used])
water = 6.4
import json
res = []
for part, (name, P, O) in placed:
    desc = crpak.xor80(em[name]).decode("latin-1")
    mesh = [l.split(":", 1)[1].strip() for l in desc.splitlines() if l.startswith("Mesh File Name:")][0]
    tex = [l.split(":", 1)[1].strip() for l in desc.splitlines() if l.startswith("Main Texture:")][0]
    b = wm[mesh]
    d = deck(b)
    fr = frame(P, O)
    ends = [to_world(fr, P, (0, deck_at(d, z), z)) for z in (d["z0"], d["z1"])]
    print(f"\n== {part} {name.split('/')[-1]}  tex {tex}")
    print(f"   slots (slot, nv, nt): {d['slots']}; deck marks {len(d['marks'])}; z0 {d['z0']:.2f} z1 {d['z1']:.2f} span {d['z1']-d['z0']:.2f} m half-width {d['half']:.2f}")
    print(f"   pos {P} look {O}; forward {[round(q,4) for q in fr[2]]}; pitch {math.degrees(math.asin(fr[2][1])):.2f} deg")
    print(f"   local deck y: min {min(d['y']):.2f} max {max(d['y']):.2f} first {d['y'][0]:.2f} last {d['y'][-1]:.2f}")
    for z, e in zip((d["z0"], d["z1"]), ends):
        print(f"   end z={z:.1f}: world ({e[0]:.2f},{e[1]:.2f},{e[2]:.2f}); ground now {height(H, e[0], e[2]):.2f}, factory {height(H0, e[0], e[2]):.2f}")
    # profile along the deck every 20 m
    prof = []
    nz = int((d["z1"] - d["z0"]) // 20) + 1
    for k in range(nz + 1):
        z = min(d["z0"] + 20 * k, d["z1"])
        w = to_world(fr, P, (0, deck_at(d, z), z))
        prof.append((round(z, 1), round(w[0], 1), round(w[2], 1), round(w[1], 2), round(height(H, w[0], w[2]), 2), round(height(H0, w[0], w[2]), 2)))
    print("   profile (local z, x, z, deck y, ground now, ground factory):")
    for p_ in prof:
        print("     ", p_)
    res.append(dict(part=part, name=name, mesh=mesh, P=P, O=O, z0=d["z0"], z1=d["z1"], half=d["half"], y=d["y"]))
json.dump(res, open(os.path.join(OUT, "bridges.json"), "w"))
