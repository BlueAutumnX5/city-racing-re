"""Long bridge mesh facts: slot vertex/triangle counts (u16 index limit), per-slot bounds sphere, collision-slot triangle
edge lengths, and the same for the shipped Type-03 S200 and every shipped bridge (longest edges)."""
import sys, os, math, struct
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
W = common.pmap(common.ED, "World")
u = lambda b, o: struct.unpack_from("<I", b, o)[0]
f = lambda b, o: struct.unpack_from("<f", b, o)[0]


def slots(b):
    used = [i for i in range(16) if u(b, 0x40 + i * 4)]
    o = 0xC0 + len(used) * 40
    out = []
    for k, i in enumerate(used):
        nv, nt = u(b, 0x40 + i * 4), u(b, 0x80 + i * 4)
        g = 0xC0 + k * 40
        bounds = [f(b, g + q * 4) for q in range(10)]
        out.append((i, o, nv, o + nv * 32, nt, bounds))
        o += nv * 32 + nt * 6
    return out


def report(name):
    b = W[name]
    lines = [name]
    for i, at, nv, ix, nt, bd in slots(b):
        v = [struct.unpack_from("<3f", b, at + k * 32) for k in range(nv)]
        edges = []
        maxidx = 0
        for t in range(nt):
            a, c, e = struct.unpack_from("<3H", b, ix + t * 6)
            maxidx = max(maxidx, a, c, e)
            for p, q in ((a, c), (c, e), (e, a)):
                edges.append(math.dist(v[p], v[q]))
        edges.sort()
        zs = [p[2] for p in v]; ys = [p[1] for p in v]
        lines.append(f"  slot {i:2d}: {nv} verts (u16 room {65535 - nv}), {nt} tris, max index {maxidx}; z {min(zs):.1f}..{max(zs):.1f} y {min(ys):.1f}..{max(ys):.1f}; "
                     f"bounds min {bd[0]:.1f},{bd[1]:.1f},{bd[2]:.1f} max {bd[3]:.1f},{bd[4]:.1f},{bd[5]:.1f} centre z {bd[8]:.1f} r {bd[9]:.1f}; "
                     f"longest edge {edges[-1]:.1f} m, p99 {edges[int(len(edges) * .99)]:.1f}, median {edges[len(edges) // 2]:.1f}")
    return lines


out = []
for n in ["Data/Static/Bridges/Type-03/S200.msh", "Data/Static/Bridges/Custom/Type_03_S200_04197_100.msh",
          "Data/Static/Bridges/Custom/Type_04_S090_00652_100.msh", "Data/Static/Bridges/Custom/Type_05_S120_01238_100.msh"]:
    out += report(n)
# all shipped bridges: longest collision edge
out.append("shipped bridges, slot 12 longest edge / radius:")
for n in sorted(k for k in W if k.startswith("Data/Static/Bridges/Type-") and k.endswith(".msh")):
    for i, at, nv, ix, nt, bd in slots(W[n]):
        if i == 12:
            b = W[n]
            v = [struct.unpack_from("<3f", b, at + k * 32) for k in range(nv)]
            m = 0
            for t in range(nt):
                a, c, e = struct.unpack_from("<3H", b, ix + t * 6)
                m = max(m, math.dist(v[a], v[c]), math.dist(v[c], v[e]), math.dist(v[e], v[a]))
            out.append(f"  {n}: {nv} v {nt} t, longest edge {m:.1f}, r {bd[9]:.1f}, z {bd[2]:.1f}..{bd[5]:.1f}")
print("\n".join(out))
open(r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_bridge\b5_mesh.txt", "w").write("\n".join(out))
