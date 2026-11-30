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


def setlinks(buf, i, lst):
    o = i * REC
    for s in range(4):
        struct.pack_into("<I", buf, o + 0x10 + 4 * s, (DISK + lst[s] * REC) if s < len(lst) else 0)
    buf[o + 0x20] = len(lst)
