import os, sys, struct, random
from collections import Counter
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work"); sys.path.insert(0, '.')
os.environ["RACESIM_WORLD"] = r"D:\Projects Overflow\City Racing Editor\Data"
from racesim import Sim, ROUTE, REC
from groups import comps
from scan import links, adj, N
from racecheck_lib import keep_links, run, setlinks, DISK
b = bytearray(open(r'D:\Projects Overflow\City Racing Editor\Edits\routes-backup-4.bin','rb').read()[:N*N*REC])
sim = Sim([])
sim.route = bytes(b)
sim.mu.mem_write(ROUTE, bytes(b)); keep_links(sim, bytes(b))
A = comps(bytes(b), False); big = Counter(A.values()).most_common(1)[0][0]
isl = [i for i in A if A[i] != big]
main = [i for i in A if A[i] == big]
print("backup-4 map (tool-9 chains, boxes 5-8.6 m apart), saved links kept, NO astarfix (as the RE install)")
run(sim, isl, 200, "courses started on tool-9 boxes")
run(sim, main, 200, "courses started elsewhere")
# the fix: one touching box in each gap, links rerouted through it
far = [(i, j) for i in range(N*N) if b[i*REC] == 3 for j in links(bytes(b), i) if not adj(i, j) and i < j]
added = skipped = 0
for a, c in far:
    ca, ra, cc, rc = a % N, a // N, c % N, c // N
    steps = max(abs(ca-cc), abs(ra-rc))
    path = [a] + [round(ra + (rc-ra)*t/steps)*N + round(ca + (cc-ca)*t/steps) for t in range(1, steps)] + [c]
    if any(b[i*REC] == 3 for i in path[1:-1]):
        skipped += 1; continue
    la = [x for x in links(bytes(b), a) if x != c]; lc = [x for x in links(bytes(b), c) if x != a]
    for k in range(1, len(path)-1):
        i = path[k]; o = i*REC
        struct.pack_into("<I", b, o, 3)
        ya, yc = struct.unpack_from("<f", b, a*REC+8)[0], struct.unpack_from("<f", b, c*REC+8)[0]
        struct.pack_into("<fff", b, o+4, -1198+4*(i % N), ya + (yc-ya)*k/(len(path)-1), 1198-4*(i//N))
        b[o+0x21] = 250; b[o+0x22] = b[a*REC+0x22]
        setlinks(b, i, [path[k-1], path[k+1]]); added += 1
    setlinks(b, a, la + [path[1]]); setlinks(b, c, lc + [path[-2]])
sim.route = bytes(b); sim.mu.mem_write(ROUTE, bytes(b)); keep_links(sim, bytes(b))
A2 = comps(bytes(b), False)
print(f"\nsame map, {added} gap boxes added on {len(far)-skipped} far links ({skipped} skipped): adjacency comps {len(set(A2.values()))}")
run(sim, isl, 200, "courses started on the same boxes")
