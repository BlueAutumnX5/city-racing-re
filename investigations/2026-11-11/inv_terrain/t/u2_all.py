exec(open("u1_bvhgame.py").read().split("W = pmap")[0])
W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
tot = {"files":0, "ship_q":0, "ship_cb":0, "fix_q":0, "fix_cb":0, "fix_bad":0, "deser_fail":0}
for n in names:
    b = W[n]; size = struct.unpack_from("<I", b, 0)[0]; blob = b[4:4+size]; p = 4+size
    nv, ni = struct.unpack_from("<II", b, p); V = np.frombuffer(b, "<f4", nv*4, p+8).reshape(nv, 4); nt = ni//3
    a = run(blob, V, nt, halves=(2.5,), step=2); f = run(blob[:0xA8] + b"\0"*8 + blob[0xA8:], V, nt, halves=(2.5,), step=2)
    tot["files"] += 1
    if not a["deser"] or not f["deser"]: tot["deser_fail"] += 1; continue
    tot["ship_q"] += a["queries"]; tot["ship_cb"] += a["queries_with_callbacks"] + a["invalid_leaf_calls"]*0
    tot["fix_q"] += f["queries"]; tot["fix_cb"] += f["queries_with_callbacks"]; tot["fix_bad"] += f["invalid_leaf_calls"]
print(tot)
