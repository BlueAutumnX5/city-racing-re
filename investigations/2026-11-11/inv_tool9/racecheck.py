"""READ-ONLY: the game's REAL course walker + A* (racesim, Unicorn) on the Editor copy's map, with the saved links kept
(as keeplinks does in-game), courses started on the player's islands vs elsewhere. Then the same with the far-link gaps
filled by touching boxes (what the proposed tool-9 fix would write), in emulated memory only."""
import os, sys, struct, random
from collections import Counter
WORK = r"D:\Projects Overflow\City Racing Work"
HERE = r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_tool9"
sys.path.insert(0, WORK); sys.path.insert(0, HERE)
os.environ["RACESIM_WORLD"] = r"D:\Projects Overflow\City Racing Editor\Data"
import racesim
from racesim import Sim, ROUTE, REC
from groups import comps
from scan import links, adj, N

DISK = 0x01967a20

def keep_links(sim, route):
    mem = bytearray(sim.mu.mem_read(ROUTE, len(route)))
    for i in range(N * N):
        o = i * REC
        if route[o] != 3:
            continue
        deg = min(route[o + 0x20], 4)
        mem[o + 0x20] = deg
        for s in range(4):
            p = struct.unpack_from("<I", route, o + 0x10 + 4 * s)[0]
            v = ROUTE + (p - DISK) if s < deg else 0
            struct.pack_into("<I", mem, o + 0x10 + 4 * s, v & 0xFFFFFFFF)
    sim.mu.mem_write(ROUTE, bytes(mem))
    return mem

def run(sim, starts, n, label):
    random.seed(7)
    why = Counter(); jumps = 0
    for k in range(n):
        r = sim.race(0.6, start=random.choice(starts))
        why[r["why"]] += 1
        cells = r["cells"][:r["count"]]
        jumps += any(max(abs(a[0] - b[0]), abs(a[1] - b[1])) > 1 for a, b in zip(cells, cells[1:])) if r["ok"] else 0
    print(f"  {label}: {n} courses -> {dict(why)}; ok courses with a straight jump (route points not touching): {jumps}")

sim = Sim(["astarfix"])
route = sim.route
mem = keep_links(sim, route)
A = comps(route, False)
L = comps(route, True)
islandC = [i for i in A if A[i] == 3]
islandB = [i for i in A if A[i] == 4]
loopA = [i for i in L if L[i] == 4 and A[i] not in (3, 4)]
comp3 = [i for i in L if L[i] == 3]
main = [i for i in L if L[i] == 1]
print("Editor map, saved links kept, astarfix on, progress 0.6")
run(sim, islandC, 150, "start on island C (top of the player's loop, 96 cells, reached only through far links)")
run(sim, islandB, 100, "start on island B (9 cells between two far links)")
run(sim, loopA, 100, "start on the loop's part that touches the stock roads")
run(sim, comp3, 100, "start on link comp 3 (a drawn dirt line, 88 cells, all touching)")
run(sim, main, 150, "start anywhere on the main network")

# fill: put touching boxes along each far link (the fix's behaviour), chain-linked, in emulated memory only
far = []
for i in range(N * N):
    if route[i * REC] == 3:
        for j in links(route, i):
            if not adj(i, j) and i < j:
                far.append((i, j))
from_disk = bytearray(route)
def setlinks(buf, i, lst):
    o = i * REC
    for s in range(4):
        struct.pack_into("<I", buf, o + 0x10 + 4 * s, (DISK + lst[s] * REC) if s < len(lst) else 0)
    buf[o + 0x20] = len(lst)
added = 0
for a, b in far:
    ca, ra, cb, rb = a % N, a // N, b % N, b // N
    steps = max(abs(ca - cb), abs(ra - rb))
    path = [a]
    for t in range(1, steps):
        c = round(ca + (cb - ca) * t / steps); r = round(ra + (rb - ra) * t / steps)
        path.append(r * N + c)
    path.append(b)
    # unlink a-b, chain the path
    la = [x for x in links(from_disk, a) if x != b]; lb = [x for x in links(from_disk, b) if x != a]
    for k, i in enumerate(path):
        if 0 < k < len(path) - 1:
            if from_disk[i * REC] == 3:
                print("  (gap cell already a box:", i % N, i // N, ")")
            o = i * REC
            struct.pack_into("<I", from_disk, o, 3)
            xa = -1198 + 4 * (i % N); za = 1198 - 4 * (i // N)
            ya = struct.unpack_from("<f", route, a * REC + 8)[0] + (struct.unpack_from("<f", route, b * REC + 8)[0] - struct.unpack_from("<f", route, a * REC + 8)[0]) * k / (len(path) - 1)
            struct.pack_into("<fff", from_disk, o + 4, xa, ya, za)
            from_disk[o + 0x21] = 250; from_disk[o + 0x22] = route[a * REC + 0x22]
            setlinks(from_disk, i, [path[k - 1], path[k + 1]])
            added += 1
    setlinks(from_disk, a, la + [path[1]]); setlinks(from_disk, b, lb + [path[-2]])
print(f"\nSAME map with the {len(far)} far links replaced by {added} touching boxes (the fix), emulated memory only")
sim.mu.mem_write(ROUTE, bytes(from_disk))
keep_links(sim, bytes(from_disk))
A2 = comps(bytes(from_disk), False)
print("  adjacency comps now:", Counter(A2.values()).most_common(4))
run(sim, islandC, 150, "start on old island C")
run(sim, islandB, 100, "start on old island B")
