exec(open("t7_bumpy.py").read().split("out = []")[0])
res = {}
for layer, lift in (("Roads.msh", 0.2), ("RoadsSectoring.msh", 0.24)):
    d = []
    for n in sorted(W):
        if not n.endswith("/" + layer): continue
        V, T = M.parse(W[n])
        for p, nrm, col, uv0, uv1 in V:
            placed = M.placed_look(uv1) if layer == "Roads.msh" else None
            if layer == "Roads.msh" and not placed: continue
            if layer == "RoadsSectoring.msh":
                continue
            d.append(p[1] - (max5(p[0], p[2]) + lift))
    d = np.array(d)
    print(layer, "placed vertices", len(d), "y-(max5+lift) p1/50/99/max", np.percentile(d, [1, 50, 99, 100]).round(3).tolist(), "lifted >1cm:", int((d > 0.01).sum()), "below -1cm:", int((d < -0.01).sum()))
