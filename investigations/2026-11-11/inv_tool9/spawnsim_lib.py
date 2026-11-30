"""READ-ONLY emulation of the spawner's route choice (0x4315e0): p1 = ring point D from the anchor (0x42db00), p2 = ring point
D from p1, route = A* 0x42d260 over 8-touching kind-3 cells only (links ignored). Success needs p1, p2 in one
adjacency component. Reports, per kind-3 cell group, how often a spawned car's route can START on it (= p1 lands there
and the route exists)."""
import sys, struct, math, random
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_tool9")
from scan import load, links, rec, N, REC, CELLS
from groups import comps
import worldlayer as wl

def cell(x, z):
    return int((x + 1200) / 4), int(-((z - 1200) / 4))

def ring(b, x, z, D):
    out = []; last = [None, None]
    t = -D
    while D >= t:
        dz = math.sqrt(max(D*D - t*t, 0))
        for k, zz in enumerate((z + dz, z - dz)):
            c, r = cell(x + t, zz)
            if (c, r) != last[k] and 0 <= c < N and 0 <= r < N:
                last[k] = (c, r)
                if b[(r*N + c)*REC] == 3:
                    out.append(r*N + c)
        t += 4 * 0.3333
    return out

def pt(b, i):
    return struct.unpack_from('<fff', b, i*REC + 4)

