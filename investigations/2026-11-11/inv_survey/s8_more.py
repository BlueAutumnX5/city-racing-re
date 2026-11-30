import pickle, sys
from s7_routes2 import *
from mesh import parse, placed_look, raster

print("\n\n######## s8")
# (a) pre-Apply Map Editor cells
pre_set = set(pre)
print("pre-Apply RE cells (factory 2->3 etc):", len(pre))
xs = [dec(rec(gr_o, i))["x"] for i in pre]; zs = [dec(rec(gr_o, i))["z"] for i in pre]
print("  bbox x %.0f..%.0f z %.0f..%.0f" % (min(xs), max(xs), min(zs), max(zs)))
print("  editor kinds at those cells:", Counter(gr_e[i * REC] for i in pre).most_common(), " equal to pre-Apply:", sum(1 for i in pre if rec(gr_e, i) == rec(gr_o, i)),
      " equal to factory:", sum(1 for i in pre if rec(gr_e, i) == rec(gr_f, i)))
diffs = Counter()
for i in pre:
    a, b = dec(rec(gr_o, i)), dec(rec(gr_e, i))
    diffs[tuple(sorted(k for k in a if a[k] != b[k]))] += 1
print("  fields differing pre-Apply vs editor:", diffs.most_common(6))

# (b) deck boxes
print("\nkind-3 boxes on custom decks (editor): y - deck")
for i in k3e:
    d = De[i]
    ob = on_bridge(d["x"], d["z"])
    if ob and abs(d["y"] - ob[1]) < 3:
        tag = "NEW" if i in newset else "old"
        nl = [(cr(j), round(math.hypot(De[j]['x'] - d['x'], De[j]['z'] - d['z']), 1)) for j in d["links"]]
        print(f"   {ob[0][:14]} {cr(i)} {tag} y {d['y']:.2f} deck {ob[1]:.2f} dy {d['y']-ob[1]:+.2f} lane {d['lane']} deg {d['deg']} off-centre {math.hypot(d['x']-cx(cr(i)[0]), d['z']-cz(cr(i)[1])):.2f} links {nl}")

# (e) nearest old kind-3 to open ends of chains
oldk3 = [i for i in k3e if i not in newset]
for (x, z) in [(966, 357), (-862, 836), (-854, -1190), (830, -504), (734, 1063), (733, 1063), (771, 940), (-230, -1026)]:
    j = min(oldk3, key=lambda j: math.hypot(De[j]["x"] - x, De[j]["z"] - z))
    n = min((i for i in newset), key=lambda i: math.hypot(E[i]["x"] - x, E[i]["z"] - z))
    print(f"open end ({x},{z}) box {cr(n)} deg {De[n]['deg']}: nearest shipped/old box {cr(j)} at ({De[j]['x']:.1f},{De[j]['z']:.1f}) {math.hypot(De[j]['x']-x, De[j]['z']-z):.1f} m, its deg {De[j]['deg']}")

# (d) road meshes under the new AI-line-only chains + under the bridge decks
grid, comps, root = pickle.load(open(os.path.join(OUT, "roadgrid.pkl"), "rb"))
wm_ = pmap(ED, "World")
def mesh_at_parts(parts):
    g = defaultdict(list)
    for p in parts:
        n = f"Data/Landscape/{p}/Roads.msh"
        if n not in wm_: continue
        V, T = parse(wm_[n])
        pl = [placed_look(v[4]) for v in V]
        for gx, gz, y, ti in raster([(V[t[0]][0], V[t[1]][0], V[t[2]][0]) for t in T], 2.0):
            t = T[ti]
            g[(gx, gz)].append(("placed" if all(pl[k] for k in t) else "shipped", round(y, 2), p))
    return g
def part_of(x, z):
    return f"{int((x + 1200) // 120):02d}_{int((1200 - z) // 120):02d}"
for comp in chains:
    parts = {part_of(E[i]["x"], E[i]["z"]) for i in comp}
    g = mesh_at_parts(parts)
    cov = Counter()
    for i in comp:
        x, z = E[i]["x"], E[i]["z"]
        hit = g.get((int(x // 2), int(z // 2)), []) + g.get((int(x // 2) + 1, int(z // 2)), []) + g.get((int(x // 2), int(z // 2) + 1), [])
        kinds = {h[0] for h in hit}
        cov["placed" if "placed" in kinds else ("shipped" if kinds else "no road mesh")] += 1
    xs = [E[i]["x"] for i in comp]; zs = [E[i]["z"] for i in comp]
    print(f"chain {len(comp)} at x {min(xs):.0f}..{max(xs):.0f} z {min(zs):.0f}..{max(zs):.0f}: boxes over {dict(cov)}")

# bridge clearance and meshes under the decks
for br in bridges:
    nm = br["name"].split("/")[-1][:-4]
    r, up, f = br["fr"]; P = br["P"]
    worst = (1e9, None); poke = 0; samples = 0
    parts = set()
    pts = []
    z = br["z0"]
    while z <= br["z1"]:
        for lx in [k * 1.0 for k in range(-int(br["half"]), int(br["half"]) + 1)]:
            ly = deck_at(br, z)
            w = [P[k] + r[k] * lx + up[k] * ly + f[k] * z for k in range(3)]
            g = height(H, w[0], w[2])
            samples += 1
            c_ = w[1] - g
            if c_ < worst[0]:
                worst = (c_, (round(w[0], 1), round(w[2], 1), round(w[1], 2), round(g, 2), round(z, 1), lx))
            if c_ < 0: poke += 1
            parts.add(part_of(w[0], w[2])); pts.append(w)
        z += 1.0
    print(f"\n{nm}: deck clearance min {worst[0]:+.2f} m at (x,z,deck,ground,along,side) {worst[1]}; samples with ground ABOVE deck {poke}/{samples}")
    g = mesh_at_parts(parts)
    under = Counter(); ys = defaultdict(list)
    for w in pts:
        for h in g.get((int(w[0] // 2), int(w[2] // 2)), []):
            under[(h[0], h[2])] += 1; ys[(h[0], h[2])].append(w[1] - h[1])
    for k, n in sorted(under.items()):
        v = sorted(ys[k])
        print(f"   road mesh under deck: {k} {n} hits, deck minus road y min {v[0]:+.2f} med {v[len(v)//2]:+.2f} max {v[-1]:+.2f}")
