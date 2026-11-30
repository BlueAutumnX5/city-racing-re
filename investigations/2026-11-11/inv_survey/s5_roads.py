import json, math
from array import array
from collections import defaultdict, Counter
from common import *
from mesh import parse, placed_look, placed_mix, raster

wm, wf = pmap(ED, "World"), pmap(ST, "World")
H = array("f"); H.frombytes(wm["Data/Landscape/AltitudeMap.dat"])
S = 600


def height(x, z):
    fx = min(max((x + 1200) / 4, 0), 598.999); fz = min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz); u_, v = fx - c, fz - r
    a = H[r * S + c] * (1 - u_) + H[r * S + c + 1] * u_
    b = H[(r + 1) * S + c] * (1 - u_) + H[(r + 1) * S + c + 1] * u_
    return a * (1 - v) + b * v


changed = sorted({n.split("/")[2] for n in wm if n.startswith("Data/Landscape/") and n.endswith(".msh") and wm[n] != wf.get(n)})
print("parts with changed meshes:", changed)
region = set()
for p in changed:
    xx, zz = map(int, p.split("_"))
    for dx in (-1, 0, 1):
        for dz in (-1, 0, 1):
            region.add(f"{xx+dx:02d}_{zz+dz:02d}")

grid = defaultdict(list)  # (gx,gz) -> [(tag, y)]
comps = {}
for kind in ("Roads.msh", "RoadsSectoring.msh"):
    print(f"\n######## {kind}")
    for p in sorted(region):
        n = f"Data/Landscape/{p}/{kind}"
        if n not in wm:
            continue
        V, T = parse(wm[n])
        pl = [placed_look(v[4]) for v in V]
        ptris = [t for t in T if all(pl[i] for i in t)]
        mixed = [t for t in T if any(pl[i] for i in t) and not all(pl[i] for i in t)]
        stris = [t for t in T if not any(pl[i] for i in t)]
        if n in wf and wm[n] != wf[n]:
            Vf, Tf = parse(wf[n])
            fpos = Counter(tuple(round(q, 3) for q in v[0]) for v in Vf)
            epos = Counter(tuple(round(q, 3) for q in v[0]) for v, ok in zip(V, pl) if not ok)
            lost = sum((fpos - epos).values()); extra = sum((epos - fpos).values())
            prefix = V[:len(Vf)] == Vf and T[:len(Tf)] == Tf
            print(f"{p}: factory {len(Vf)}v/{len(Tf)}t -> editor {len(V)}v/{len(T)}t; placed verts {sum(pl)}, placed tris {len(ptris)}, mixed tris {len(mixed)}; "
                  f"factory part kept as exact prefix: {prefix}; shipped verts moved/missing {lost}, non-placed extra {extra}")
        elif n not in wf:
            print(f"{p}: NEW mesh {len(V)}v/{len(T)}t; placed verts {sum(pl)}, placed tris {len(ptris)}, non-placed verts {len(V)-sum(pl)}")
        if kind != "Roads.msh":
            continue
        # placed components by shared vertex index
        par = list(range(len(V)))
        def f(i):
            while par[i] != i:
                par[i] = par[par[i]]; i = par[i]
            return i
        first = {}
        for i in range(len(V)):
            if pl[i]:
                k = (round(V[i][0][0], 1), round(V[i][0][2], 1))
                if k in first:
                    par[f(i)] = f(first[k])
                else:
                    first[k] = i
        for t in ptris:
            a = f(t[0]); par[f(t[1])] = a; par[f(t[2])] = f(t[0])
        groups = defaultdict(list)
        for t in ptris:
            groups[f(t[0])].append(t)
        for gi, (root, ts) in enumerate(sorted(groups.items(), key=lambda kv: -len(kv[1]))):
            vs = sorted({i for t in ts for i in t})
            xs = [V[i][0][0] for i in vs]; zs = [V[i][0][2] for i in vs]; ys = [V[i][0][1] for i in vs]
            above = [V[i][0][1] - height(V[i][0][0], V[i][0][2]) for i in vs if (V[i][2] >> 24) >= 128]
            mixes = Counter(round(placed_mix(V[i][4])) for i in vs)
            alphas = Counter(V[i][2] >> 24 for i in vs)
            tag = f"P{p}#{gi}"
            comps[tag] = dict(part=p, tris=len(ts), x=(min(xs), max(xs)), z=(min(zs), max(zs)), y=(min(ys), max(ys)),
                              above=(min(above), sorted(above)[len(above)//2], max(above)) if above else None,
                              mix=mixes.most_common(4), alpha=alphas.most_common(4))
            print(f"   comp {tag}: {len(ts)} tris, x {min(xs):.0f}..{max(xs):.0f} z {min(zs):.0f}..{max(zs):.0f} y {min(ys):.2f}..{max(ys):.2f}; "
                  f"solid-vertex height over land min/med/max {comps[tag]['above'] and tuple(round(q,2) for q in comps[tag]['above'])}; mix {mixes.most_common(3)} alpha {alphas.most_common(3)}")
            tri3 = [(V[t[0]][0], V[t[1]][0], V[t[2]][0]) for t in ts]
            for gx, gz, y, _ in raster(tri3, 1.0):
                grid[(gx, gz)].append((tag, y))
        tri3 = [(V[t[0]][0], V[t[1]][0], V[t[2]][0]) for t in stris + mixed]
        for gx, gz, y, _ in raster(tri3, 1.0):
            grid[(gx, gz)].append(("S" + p, y))

# merge placed components across parts that touch (share a grid point)
par = {t: t for t in comps}
def f(t):
    while par[t] != t:
        par[t] = par[par[t]]; t = par[t]
    return t
for k, lst in grid.items():
    ps = set()
    for dx in (-1, 0, 1):
        for dz in (-1, 0, 1):
            ps |= {t for t, _ in grid.get((k[0] + dx, k[1] + dz), []) if t.startswith("P")}
    ps = sorted(ps)
    for a in ps[1:]:
        # touching inside the same grid point: same road crossing a part edge, or two roads crossing
        if comps[a]["part"] != comps[ps[0]]["part"]:
            par[f(a)] = f(ps[0])
roads = defaultdict(list)
for t in comps:
    roads[f(t)].append(t)
print("\nplaced roads after joining pieces across part edges:", len(roads))
for r, ts in roads.items():
    x0 = min(comps[t]["x"][0] for t in ts); x1 = max(comps[t]["x"][1] for t in ts)
    z0 = min(comps[t]["z"][0] for t in ts); z1 = max(comps[t]["z"][1] for t in ts)
    print(f"  road {r}: pieces {ts}, x {x0:.0f}..{x1:.0f} z {z0:.0f}..{z1:.0f}, tris {sum(comps[t]['tris'] for t in ts)}")

# junction spots: grid points covered by a placed road and a shipped road, or by two different placed pieces of the same part
spots = defaultdict(list)
for k, lst in grid.items():
    P = {f(t) for t, _ in lst if t.startswith("P")}
    Sh = [y for t, y in lst if t.startswith("S")]
    if P and Sh:
        spots["placed+shipped"].append((k, sorted(P), max(y for t, y in lst if t.startswith("P")), max(Sh)))
    if len(P) > 1:
        spots["placed+placed"].append((k, sorted(P), None, None))
for kind, pts in spots.items():
    # cluster 8-connected within 3 m
    left = {p[0]: p for p in pts}; seen = set(); cl = []
    for k in left:
        if k in seen:
            continue
        q = [k]; seen.add(k); comp = []
        while q:
            a = q.pop(); comp.append(left[a])
            for dx in range(-3, 4):
                for dz in range(-3, 4):
                    b = (a[0] + dx, a[1] + dz)
                    if b in left and b not in seen:
                        seen.add(b); q.append(b)
        cl.append(comp)
    print(f"\n{kind}: {len(pts)} m2 in {len(cl)} spots")
    for comp in sorted(cl, key=len, reverse=True):
        xs = [c[0][0] for c in comp]; zs = [c[0][1] for c in comp]
        who = sorted({t for c in comp for t in c[1]})
        dy = [c[2] - c[3] for c in comp if c[2] is not None]
        extra = f"; placed minus shipped y: min {min(dy):+.2f} med {sorted(dy)[len(dy)//2]:+.2f} max {max(dy):+.2f}" if dy else ""
        print(f"   {len(comp)} m2 at x {min(xs)}..{max(xs)} z {min(zs)}..{max(zs)} (centre {sum(xs)/len(xs):.0f},{sum(zs)/len(zs):.0f}); roads {who}{extra}")
json.dump({k: [list(map(float, v)) if isinstance(v, tuple) else v for v in []] for k in []}, open(os.path.join(OUT, "dummy.json"), "w"))
import pickle
pickle.dump((dict(grid), comps, {t: f(t) for t in comps}), open(os.path.join(OUT, "roadgrid.pkl"), "wb"))
