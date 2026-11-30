exec(open("t2_bvh.py").read().split("W = pmap")[0])
W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
inside = tot = 0
for n in names:
    blob, verts, idx, h, nodes, subs, tail = parse(W[n]); V = verts[:, :3]
    T = idx.reshape(-1, 3); lo = V[T].min(1); hi = V[T].max(1)
    for c in V:
        x, z = c[0]+0.05, c[2]+0.05; tot += 1
        inside += bool(((lo[:,0] <= x) & (hi[:,0] >= x) & (lo[:,2] <= z) & (hi[:,2] >= z)).any())
print("rays whose xz lies in some triangle's xz box:", inside, "of", tot)
