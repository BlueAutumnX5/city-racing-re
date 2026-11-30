import json, math
from array import array
from collections import Counter, defaultdict
from s6_routes import *
from objs import deck_at, frame

wm = pmap(ED, "World")
H = array("f"); H.frombytes(wm["Data/Landscape/AltitudeMap.dat"])
H0 = array("f"); H0.frombytes(pmap(ST, "World")["Data/Landscape/AltitudeMap.dat"])
S = 600


def height(h, x, z):
    fx = min(max((x + 1200) / 4, 0), 598.999); fz = min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz); u_, v = fx - c, fz - r
    a = h[r * S + c] * (1 - u_) + h[r * S + c + 1] * u_
    b = h[(r + 1) * S + c] * (1 - u_) + h[(r + 1) * S + c + 1] * u_
    return a * (1 - v) + b * v


bridges = json.load(open(os.path.join(OUT, "bridges.json")))
for br in bridges:
    br["fr"] = frame(br["P"], br["O"])


def on_bridge(x, z):
    """(bridge short name, deck y, side, along) if (x,z) is inside a custom deck footprint"""
    best = None
    for br in bridges:
        r, up, f = br["fr"]; P = br["P"]
        y = P[1]
        for _ in range(3):
            d = (x - P[0], y - P[1], z - P[2])
            lx = d[0] * r[0] + d[1] * r[1] + d[2] * r[2]
            lz = d[0] * f[0] + d[1] * f[1] + d[2] * f[2]
            if abs(lx) > br["half"] or lz < br["z0"] or lz > br["z1"]:
                break
            ly = deck_at(br, lz)
            y = P[1] + r[1] * lx + up[1] * ly + f[1] * lz
        else:
            nm = br["name"].split("/")[-1][:-4]
            if best is None or y > best[1]:
                best = (nm, y, lx, lz)
    return best


print("\n=== editor vs routes-original.bin (the RE world before the first Apply) ===")
ch_o = diffcells(gr_o, gr_e)
print("cells differing:", len(ch_o), " (vs factory:", len(ch), ")")
only_f = sorted(set(ch) - set(ch_o)); only_o = sorted(set(ch_o) - set(ch))
print("differ from factory but equal to the pre-Apply RE world:", len(only_f), " differ from pre-Apply RE but equal to factory:", len(only_o))
pre = diffcells(gr_f, gr_o)
print("pre-Apply RE world vs factory (Map Editor / activate.py era):", len(pre), Counter((gr_f[i*REC], gr_o[i*REC]) for i in pre).most_common())

E = {i: dec(rec(gr_e, i)) for i in ch}
F = {i: dec(rec(gr_f, i)) for i in ch}
new3 = [i for i in ch if E[i]["kind"] == 3 and F[i]["kind"] != 3]
chg3 = [i for i in ch if E[i]["kind"] == 3 and F[i]["kind"] == 3]
print(f"\nnew kind-3 boxes: {len(new3)}, factory kind-3 boxes changed: {len(chg3)}")
print("new kind-3 byte +0x20 deg:", sorted(Counter(E[i]['deg'] for i in new3).items()), " +0x21:", Counter(E[i]['way'] for i in new3).most_common(4),
      " +0x22:", Counter(E[i]['lane'] for i in new3).most_common(12), " +0x23:", Counter(E[i]['b23'] for i in new3).most_common(3))
print("new kind-3 +1..3:", Counter(E[i]['k123'] for i in new3).most_common(3), " col/row ok:", sum(1 for i in new3 if (E[i]['col'], E[i]['row']) == cr(i)), " tail:", Counter(E[i]['tail'] for i in new3).most_common(2),
      " unused pointer slots:", Counter(tuple(E[i]['ptr_tail']) for i in new3).most_common(3))
for i in chg3:
    a, b = F[i], E[i]
    diff = {k: (a[k], b[k]) for k in a if a[k] != b[k]}
    print(f"   changed factory box {cr(i)} at ({b['x']:.1f},{b['z']:.1f}): {diff}")

# links of every kind-3 box in the editor map
k3e = [i for i in range(CELLS) if gr_e[i * REC] == 3]
De = {i: dec(rec(gr_e, i)) for i in k3e}
far, far_cells = [], set()
asym = 0
for i in k3e:
    for j in De[i]["links"]:
        (c, r), (c2, r2) = cr(i), cr(j)
        if j not in De:
            print("   link to a non-kind-3 cell!", cr(i), "->", cr(j), gr_e[j * REC]); continue
        if i not in De[j]["links"]:
            asym += 1
        if max(abs(c - c2), abs(r - r2)) > 1 and i < j:
            far.append((i, j)); far_cells |= {i, j}
print(f"\neditor kind-3 links: one-way links {asym}; links joining NON-touching boxes: {len(far)}")
# characterise each new box: off-centre offset, y over ground, deck
rows = []
for i in new3:
    d = E[i]; c, r = cr(i)
    off = math.hypot(d["x"] - cx(c), d["z"] - cz(r))
    g = height(H, d["x"], d["z"])
    ob = on_bridge(d["x"], d["z"])
    nfar = sum(1 for j in d["links"] if max(abs(cr(j)[0] - c), abs(cr(j)[1] - r)) > 1)
    rows.append((i, off, d["y"] - g, ob, nfar))
print("new boxes with a far link (tool-9 style):", sum(1 for r_ in rows if r_[4]), " without:", sum(1 for r_ in rows if not r_[4]))
print("offset from cell centre: far-linked median", sorted(r_[1] for r_ in rows if r_[4])[len([1 for r_ in rows if r_[4]])//2] if any(r_[4] for r_ in rows) else None,
      " others median", sorted(r_[1] for r_ in rows if not r_[4])[len([1 for r_ in rows if not r_[4]])//2])

# chains: connected components of NEW kind-3 boxes by links
newset = set(new3)
seen = set(); chains = []
for i in new3:
    if i in seen: continue
    q = [i]; seen.add(i); comp = []
    while q:
        a = q.pop(); comp.append(a)
        for j in De[a]["links"]:
            if j in newset and j not in seen:
                seen.add(j); q.append(j)
    chains.append(comp)
chains.sort(key=len, reverse=True)
print(f"\nchains of new boxes: {len(chains)}")
info = {r_[0]: r_ for r_ in rows}
for comp in chains:
    xs = [E[i]["x"] for i in comp]; zs = [E[i]["z"] for i in comp]; ys = [E[i]["y"] for i in comp]
    ext = sorted({j for i in comp for j in De[i]["links"] if j not in newset})
    ends = [i for i in comp if len(De[i]["links"]) == 1]
    juncs = [i for i in comp if len(De[i]["links"]) >= 3]
    nfar = sum(info[i][4] for i in comp) // 1
    dk = Counter(info[i][3][0] if info[i][3] else "-" for i in comp)
    lanes = Counter(E[i]["lane"] for i in comp).most_common(3)
    print(f" chain {len(comp)} boxes: x {min(xs):.0f}..{max(xs):.0f} z {min(zs):.0f}..{max(zs):.0f} y {min(ys):.1f}..{max(ys):.1f}; lanes {lanes}; "
          f"links to old boxes {[(cr(j), round(De[j]['y'],1)) for j in ext]}; open ends {[(round(E[i]['x']), round(E[i]['z'])) for i in ends]}; "
          f"junction boxes {len(juncs)}; far-link ends {nfar}; on decks {dict(dk)}")
# far links listed
print("\nfar links (non-touching boxes):")
for i, j in far:
    a, b = De[i], De[j]
    print(f"   {cr(i)} ({a['x']:.1f},{a['y']:.2f},{a['z']:.1f}) <-> {cr(j)} ({b['x']:.1f},{b['y']:.2f},{b['z']:.1f}) dist {math.hypot(a['x']-b['x'], a['z']-b['z']):.1f} m dy {b['y']-a['y']:+.2f}"
          f" new? {i in newset}/{j in newset}")

# level jumps: links whose two ends differ in height a lot, or where one end is on a deck and the other not
print("\nlinks with |dy| > 2 m or deck/ground mismatch:")
for i in k3e:
    for j in De[i]["links"]:
        if j <= i or j not in De: continue
        a, b = De[i], De[j]
        ba, bb = on_bridge(a["x"], a["z"]), on_bridge(b["x"], b["z"])
        la = "deck" if ba and abs(a["y"] - ba[1]) < 1.5 else ("UNDER " + ba[0] if ba else "ground")
        lb = "deck" if bb and abs(b["y"] - bb[1]) < 1.5 else ("UNDER " + bb[0] if bb else "ground")
        if abs(a["y"] - b["y"]) > 2 or (la != lb and (ba or bb)):
            print(f"   {cr(i)} y {a['y']:.2f} [{la}] <-> {cr(j)} y {b['y']:.2f} [{lb}]  dist {math.hypot(a['x']-b['x'], a['z']-b['z']):.1f} m")

# every line cell under / on custom decks
print("\nline cells inside custom deck footprints:")
for br in bridges:
    nm = br["name"].split("/")[-1][:-4]
    cnt = Counter(); under = []
    for i in range(CELLS):
        k = gr_e[i * REC]
        if k not in (2, 3, 4): continue
        c, r = cr(i)
        d = dec(rec(gr_e, i)) if k in (3, 4) else None
        x, z = (d["x"], d["z"]) if d else (cx(c), cz(r))
        ob = on_bridge(x, z)
        if not ob or ob[0] != nm: continue
        if k == 2:
            cnt["kind2 (surface)"] += 1; continue
        lvl = "deck" if abs(d["y"] - ob[1]) < 1.5 else "below"
        cnt[f"kind{k} {lvl}"] += 1
        if lvl == "below":
            under.append((cr(i), k, round(d["y"], 2), round(ob[1], 2), round(height(H, x, z), 2), i in newset))
    print(f"  {nm}: {dict(cnt)}")
    for u in under[:40]:
        print("     below:", u)
json.dump({"new3": new3}, open(os.path.join(OUT, "new3.json"), "w"))
