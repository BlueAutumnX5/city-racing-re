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

ed = load(wl.EDITOR_DATA)
A = comps(ed, False)
L = comps(ed, True)
random.seed(1)
groups = {"island C (adj comp 3, 96 cells, top of the loop)": 3, "island B (adj comp 4, 9 cells)": 4}
for D in (140.0, 280.0):
    print(f"--- ring D = {D:g} m ({'Editor exe' if D == 140 else 'RE exe, traffic_spawn_m 280'})")
    for name, comp in groups.items():
        cells = [i for i in A if A[i] == comp]
        # every route that could start on this group: p1 in the group (anchor anywhere 280 m away), p2 on p1's ring
        ok = tot = 0
        for p1 in cells:
            x, _, z = pt(ed, p1)
            r2 = ring(ed, x, z, D)
            tot += len(r2); ok += sum(1 for j in r2 if A[j] == comp)
        print(f"  {name}: p2 candidates on the ring of its cells {tot}, in the SAME adjacency comp {ok}  -> A* success {ok / max(tot, 1):.1%}")
    # control: new cells in the main adjacency comp (road-tool style, touching)
    bigA = max(set(A.values()), key=lambda c: sum(1 for v in A.values() if v == c))
    stock = load(wl.STOCK_DATA)
    new_main = [i for i in A if A[i] == bigA and stock[i*REC] != 3]
    ok = tot = 0
    for p1 in new_main:
        x, _, z = pt(ed, p1)
        r2 = ring(ed, x, z, D)
        tot += len(r2); ok += sum(1 for j in r2 if A[j] == bigA)
    print(f"  control: {len(new_main)} new cells that touch the main network: A* success {ok / max(tot, 1):.1%} of {tot}")
