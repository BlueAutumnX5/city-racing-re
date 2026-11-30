exec(open("u1_bvhgame.py").read().split("W = pmap")[0])
exec(open("t2_bvh.py").read().split("W = pmap")[0])
exec(open("u4_rays.py").read().split("tot = [0]*6")[0].split("names = sorted")[1].split("\n",1)[1])
W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
def write_blob(shipped, B):
    h = bytearray(shipped[:0xA8])
    struct.pack_into("<4f", h, 0x5C, *B.mn, 0); struct.pack_into("<4f", h, 0x6C, *B.mx, 0); struct.pack_into("<4f", h, 0x7C, *B.q, 0)
    struct.pack_into("<i", h, 0x54, B.cur); struct.pack_into("<i", h, 0x44, B.cur); struct.pack_into("<i", h, 0x48, B.cur); struct.pack_into("<i", h, 0xA4, len(B.subs))
    out = bytes(h) + b"\0"*8
    for nd in B.nodes[:B.cur]: out += struct.pack("<6Hi", *nd[0], *nd[1], nd[2])
    for a, b_, c, d in B.subs: out += struct.pack("<6Hii3i", *a, *b_, c, d, 0, 0, 0)
    return out
tb = tq = rb = rq = bad = 0
for n in names:
    b = W[n]; blob, verts, idx, h, nodes, subs, tail = parse(b); nt = len(idx)//3
    B = Bvh(verts, idx); nb = write_blob(blob, B)
    r = run(nb, verts, nt, halves=(1.0, 2.5), step=1); tq += r["queries"]; tb += r["queries_with_callbacks"]; bad += r["invalid_leaf_calls"]
    q, hh, bb = rays(nb, verts, nt, step=1); rq += q; rb += hh; bad += bb
print("editor-written blobs (Bullet 2.7x build, game quantization 65533/&0xfffe/|1, nodes at +0xB0), all", len(names), "parts:")
print(" box queries", tq, "answered", tb, "| vertical rays", rq, "answered", rb, "| invalid leaf ids", bad)
