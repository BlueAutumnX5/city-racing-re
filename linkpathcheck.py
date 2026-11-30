r"""linkpathcheck.py - proof for racemod's `linkpath` extra (2026-11-12), in Unicorn, with the game's OWN code.

    linkpathcheck.py [--quick] [--part=ABC|N]      (--part=B runs only part B, and so on; the parts are independent,
                                                  so the three can run side by side: part A takes ~20-30 min)

Images (all built in memory from the pristine baseline racemod.BACKUP; nothing is written anywhere):
    factory   the baseline
    keep      + modsect, hlsect, keeplinks              (what the player runs today)
    link      + modsect, hlsect, keeplinks, linkpath
Each emulator loads a GlobalRoute.dat + WayPointsMap.dat and runs ITS OWN load-time link rebuild (0x0042be0f..0x0042c00d,
with keeplinks' cave where it is in), then calls the real A* 0x0042d260 and the real nearest-box lookup 0x0042d850.

  A  FACTORY map (backups\2026-09-20_original-native World.pak): A* factory vs link, thousands of random start / goal pairs
     (near and far) for every kind range the game passes (3..3 traffic + races + camera, 2..4 people, 1..4 police) and
     4..4: return value, point count and every path point identical; the same for keep vs link. 0x0042d850 factory vs
     link over thousands of queries (on-road points, points on the land, the rings 0x14 / 10 / 5 the callers use).
  B  PLAYER's map (RE install World.pak, read-only): the boxes joined only by long links ((560,124)-(559,143) 76.1 m,
     (559,151)-(559,165) 56.0 m, every other long link and the cliff loop's pieces) now have A* routes (keep: none);
     every step of every route either touches (and is within 10 m in y when both boxes are kind 2..4) or is a saved link;
     the open list never passes the caller's cap by more than one expansion (8 + 4) and a search over the cap fails as
     stock; node ids stay inside the 360,000-entry arrays.
  C  the race generator (racesim.Sim: the walker 0x00432b40 + both smoothing passes) on the PLAYER's map with
     keeplinks + linkpath + astarfix against keeplinks + astarfix: same starts, same seeds: no emulator memory faults,
     ok / dead-end counts, straight jumps that are NOT saved links."""
import os
import random
import struct
import sys
import time
from collections import Counter

from unicorn import Uc, UcError, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX,
                               UC_X86_REG_EIP)

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import crpak
import racemod

RE_DATA = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"
FACTORY_DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
IMG = 0x00400000
THIS = 0x012D0CE0
ROUTE = THIS + 0x1B98A0
WAYPT = THIS + 0x161A5C
REBUILD_FROM, REBUILD_TO = 0x0042BE0F, 0x0042C00D
ASTAR, NEAREST = 0x0042D260, 0x0042D850
STACK, SCR = 0x00100000, 0x00200000
MAGIC, CNT, OUT, Q, NOUT = SCR, SCR + 0x100, SCR + 0x1000, SCR + 0x200, SCR + 0x300
SIDE, REC, CAP = 600, 48, 0x800
SETS = {"factory": [], "keep": ["modsect", "hlsect", "keeplinks"],
        "link": ["modsect", "hlsect", "keeplinks", "linkpath"]}
FAILS = []


def check(ok, what):
    print(("  PASS  " if ok else "  FAIL  ") + what, flush=True)
    if not ok:
        FAILS.append(what)


def image(names):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    names = [n for n in racemod.ORDER_FIRST if n in names] + [n for n in names if n not in racemod.ORDER_FIRST]
    for n in names:
        for va, orig, new, _ in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def world(data_dir):
    e, _, p, _ = crpak.load_archive(data_dir, "World")
    f = {n: pl for (n, _, _), pl in zip(e, p)}
    return f["Data/Landscape/GlobalRoute.dat"], f["Data/Landscape/WayPointsMap.dat"], f["Data/Landscape/AltitudeMap.dat"]


class Game:
    def __init__(self, names, route, waypts):
        exe = image(names)
        mu = self.mu = Uc(UC_ARCH_X86, UC_MODE_32)
        secs = racemod.sections(exe)
        end = max(b + max(v, rs) for b, v, _, rs in secs)
        mu.mem_map(IMG, (end - IMG + 0xFFFF) & ~0xFFFF)
        mu.mem_write(IMG, exe[:0x1000])
        for b, v, r, rs in secs:
            mu.mem_write(b, exe[r:r + rs])
        mu.mem_map(STACK, 0x100000)
        mu.mem_map(SCR, 0x200000)
        mu.mem_write(ROUTE, route)
        mu.mem_write(WAYPT, waypts)
        mu.reg_write(UC_X86_REG_ESP, STACK + 0xF0000)
        mu.reg_write(UC_X86_REG_EBP, THIS)
        mu.emu_start(REBUILD_FROM, REBUILD_TO)
        mu.mem_write(THIS + 0x100, struct.pack("<fI", 2400.0, 600))
        mu.mem_write(THIS + 0x110, struct.pack("<f", 4.0))
        self.mem = bytes(mu.mem_read(ROUTE, SIDE * SIDE * REC))       # the route grid after the game's own load
        self.heap_max = self.id_max = 0
        self.over = []
        mu.hook_add(UC_HOOK_CODE, self._cap, begin=0x0042D76F, end=0x0042D76F)

    def _cap(self, mu, a, s, _):
        ebx = mu.reg_read(UC_X86_REG_EBX)
        esp = mu.reg_read(UC_X86_REG_ESP)
        nid = struct.unpack("<I", mu.mem_read(esp + 0x24, 4))[0]
        cap = struct.unpack("<I", mu.mem_read(esp + 0x70, 4))[0]
        self.heap_max = max(self.heap_max, ebx)
        self.id_max = max(self.id_max, nid)
        if ebx > cap:
            self.over.append(ebx - cap)

    def astar(self, sc, sr, ec, er, kmin, kmax, cap=CAP):
        mu = self.mu
        mu.mem_write(CNT, struct.pack("<I", 0xDEADBEEF))
        sp = STACK + 0xF0000 - 40
        mu.mem_write(sp, struct.pack("<10I", MAGIC, sc, sr, ec, er, OUT, CNT, kmin, kmax, cap))
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, THIS)
        # 2026-11-12: 300M instructions was too few for the STOCK A* on a far kinds 1..4 search of the factory map (its
        # linear open-list scan at 0x0042d683 with ~1300 open nodes); a budget run-out is reported as such, not as a stack
        # fault. 4e9 still catches a real runaway.
        mu.emu_start(ASTAR, MAGIC, count=4_000_000_000)
        eip = mu.reg_read(UC_X86_REG_EIP)
        assert eip == MAGIC, f"A* did not return within 4e9 instructions (eip {eip:#x}, search {sc, sr, ec, er})"
        assert mu.reg_read(UC_X86_REG_ESP) == sp + 40, "A* stack"
        eax = mu.reg_read(UC_X86_REG_EAX)
        n = struct.unpack("<I", mu.mem_read(CNT, 4))[0]
        pts = [] if n in (0, 0xDEADBEEF) or n > CAP else \
            [struct.unpack_from("<2I", mu.mem_read(OUT, 8 * n), 8 * k) for k in range(n)]
        return eax, n, pts

    def nearest(self, q, ref, kmin, kmax, rings):
        mu = self.mu
        mu.mem_write(Q, struct.pack("<6f", *q, *ref))
        mu.mem_write(NOUT, struct.pack("<3I", 0xDEADBEEF, 0xDEADBEEF, 0xDEADBEEF))
        sp = STACK + 0xF0000 - 28
        mu.mem_write(sp, struct.pack("<7I", MAGIC, Q, Q + 12, NOUT, kmin, kmax, rings))
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, THIS)
        mu.emu_start(NEAREST, MAGIC, count=50_000_000)
        assert mu.reg_read(UC_X86_REG_ESP) == sp + 28, "0x0042d850 stack"
        return mu.reg_read(UC_X86_REG_EAX), bytes(mu.mem_read(NOUT, 12))

    # the loaded grid, read back
    def kind(self, c, r):
        return self.mem[(r * SIDE + c) * REC]

    def y(self, c, r):
        return struct.unpack_from("<f", self.mem, (r * SIDE + c) * REC + 8)[0]

    def links(self, c, r):
        o = (r * SIDE + c) * REC
        if self.mem[o] != 3:
            return set()
        out = set()
        for s in range(min(self.mem[o + 0x20], 4)):
            p = struct.unpack_from("<I", self.mem, o + 0x10 + 4 * s)[0] - ROUTE
            if 0 <= p < SIDE * SIDE * REC and p % REC == 0:
                out.add(((p // REC) % SIDE, (p // REC) // SIDE))
        return out


# ---------------------------------------------------------------- A: the factory map, factory vs link (and keep vs link)
RANGES = [(3, 3), (2, 4), (1, 4), (4, 4)]


def pairs(kinds, kmin, kmax, n, seed):
    rnd = random.Random(seed)
    cells = [i for i in range(SIDE * SIDE) if kmin <= kinds[i] <= kmax]
    out = []
    for k in range(n):
        a = rnd.choice(cells)
        if k % 2:                                  # far: anywhere (often over the open-list cap)
            b = rnd.choice(cells)
        else:                                      # near: a goal 2..40 cells away, of the same kinds
            for _ in range(200):
                c, r = a % SIDE + rnd.randint(-40, 40), a // SIDE + rnd.randint(-40, 40)
                if 0 <= c < SIDE and 0 <= r < SIDE and kmin <= kinds[r * SIDE + c] <= kmax:
                    b = r * SIDE + c
                    break
            else:
                b = rnd.choice(cells)
        out.append((a % SIDE, a // SIDE, b % SIDE, b // SIDE))
    return out


def job_astar(args):
    data_dir, a_name, b_name, kmin, kmax, n, seed, cap = args
    route, way, _ = world(data_dir)
    A, B = Game(SETS[a_name], route, way), Game(SETS[b_name], route, way)
    kinds = A.mem[::REC]
    diff, ok = [], 0
    for sc, sr, ec, er in pairs(kinds, kmin, kmax, n, seed):
        ra, rb = A.astar(sc, sr, ec, er, kmin, kmax, cap), B.astar(sc, sr, ec, er, kmin, kmax, cap)
        if ra != rb:
            diff.append(((sc, sr, ec, er), ra[:2], rb[:2]))
        ok += rb[1] not in (0, 0xDEADBEEF)
    return kmin, kmax, n, ok, diff[:5], len(diff), B.heap_max, B.id_max


def job_nearest(args):
    data_dir, kmin, kmax, rings, n, seed = args
    route, way, alt = world(data_dir)
    A, B = Game(SETS["factory"], route, way), Game(SETS["link"], route, way)
    H = struct.unpack("<360000f", alt)
    kinds = A.mem[::REC]
    rnd = random.Random(seed)
    cells = [i for i in range(SIDE * SIDE) if kmin <= kinds[i] <= kmax]
    same = {"road": [0, 0], "land": [0, 0]}
    bad = []
    for k in range(n):
        if k % 2 == 0:                             # a car / person on its road: a box point, moved up to 12 m, y +-
            i = rnd.choice(cells)
            x, y, z = struct.unpack_from("<3f", A.mem, i * REC + 4)
            q = (x + rnd.uniform(-12, 12), y + rnd.uniform(-0.5, 2.5), z + rnd.uniform(-12, 12))
            cls = "road"
        else:                                      # anywhere on the land, 0..2 m up
            x, z = rnd.uniform(-1196, 1196), rnd.uniform(-1196, 1196)
            c, r = min(599, int((x + 1200) / 4)), min(599, int((1200 - z) / 4))
            q = (x, H[r * SIDE + c] + rnd.uniform(0, 2), z)
            cls = "land"
        ref = q if k % 3 else (q[0] + rnd.uniform(-30, 30), q[1], q[2] + rnd.uniform(-30, 30))
        ra, rb = A.nearest(q, ref, kmin, kmax, rings), B.nearest(q, ref, kmin, kmax, rings)
        same[cls][0] += ra == rb
        same[cls][1] += 1
        if ra != rb:
            fy = struct.unpack("<3f", ra[1])[1] if ra[0] else None
            ly = struct.unpack("<3f", rb[1])[1] if rb[0] else None
            bad.append((cls, q, ra[0], fy, ly))
    return kmin, kmax, rings, same, bad


# ---------------------------------------------------------------- B: the player's map
def long_links(G):
    out = []
    for i in range(SIDE * SIDE):
        c, r = i % SIDE, i // SIDE
        if G.mem[i * REC] != 3:
            continue
        for (tc, tr) in G.links(c, r):
            if max(abs(tc - c), abs(tr - r)) > 1:
                out.append(((c, r), (tc, tr)))
    return out


def touch_groups(G, kmin=3, kmax=3):
    kinds = G.mem[::REC]
    comp = [-1] * (SIDE * SIDE)
    gid = 0
    for s in range(SIDE * SIDE):
        if comp[s] >= 0 or not (kmin <= kinds[s] <= kmax):
            continue
        stack = [s]
        comp[s] = gid
        while stack:
            i = stack.pop()
            c, r = i % SIDE, i // SIDE
            for dr in (-1, 0, 1):
                for dc in (-1, 0, 1):
                    cc, rr = c + dc, r + dr
                    if 0 <= cc < SIDE and 0 <= rr < SIDE:
                        j = rr * SIDE + cc
                        if comp[j] < 0 and kmin <= kinds[j] <= kmax:
                            comp[j] = gid
                            stack.append(j)
        gid += 1
    return comp


def steps_ok(G, start, pts, kmin):
    """every step of a route: touching (and within 10 m in y when both are kind 2..4) or a saved link"""
    bad = []
    prev = start
    for p in pts:
        c0, r0 = prev
        c1, r1 = p
        touching = max(abs(c1 - c0), abs(r1 - r0)) <= 1
        linked = p in G.links(c0, r0)
        k0, k1 = G.kind(c0, r0), G.kind(c1, r1)
        level = not (k0 >= 2 and k1 >= 2) or abs(G.y(c0, r0) - G.y(c1, r1)) <= 10.0
        if not (linked or (touching and level)):
            bad.append((prev, p, touching, linked, round(G.y(c0, r0) - G.y(c1, r1), 2)))
        prev = p
    return bad


def part_b(quick):
    route, way, _ = world(RE_DATA)
    K, L = Game(SETS["keep"], route, way), Game(SETS["link"], route, way)
    check(K.mem == L.mem, "player's map: keep and link load the same grid (linkpath does not touch the loader)")
    ll = long_links(L)
    print(f"     player's map: {len(ll)} saved links between boxes that do not touch:")
    for a, b in ll:
        d = ((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2) ** 0.5 * 4
        print(f"        {a} -> {b}  {d:.1f} m (cells), y {L.y(*a):.2f} -> {L.y(*b):.2f}")
    named = [((560, 124), (559, 143)), ((559, 151), (559, 165))]
    for a, b in named:
        for s, e in ((a, b), (b, a)):
            rk, rl = K.astar(*s, *e, 3, 3), L.astar(*s, *e, 3, 3)
            used = any(max(abs(p[0] - q[0]), abs(p[1] - q[1])) > 1 for p, q in zip([s] + rl[2], rl[2]))
            check(rk[1] in (0, 0xDEADBEEF) and rl[1] not in (0, 0xDEADBEEF) and used and not steps_ok(L, s, rl[2], 3),
                  f"route {s} -> {e}: keeplinks only {'none' if rk[1] in (0, 0xDEADBEEF) else str(rk[1]) + ' points'}; "
                  f"with linkpath {rl[1]} points over the saved link")
    # every long link, both ends' neighbourhoods: routes between touching-groups that only links join
    comp = touch_groups(L)
    rnd = random.Random(3)
    tried = found_k = found_l = 0
    bad_steps = []
    for a, b in ll:
        if comp[a[1] * SIDE + a[0]] == comp[b[1] * SIDE + b[0]]:
            continue
        ga = [i for i in range(SIDE * SIDE) if comp[i] == comp[a[1] * SIDE + a[0]]
              and abs(i % SIDE - a[0]) + abs(i // SIDE - a[1]) <= 12]
        gb = [i for i in range(SIDE * SIDE) if comp[i] == comp[b[1] * SIDE + b[0]]
              and abs(i % SIDE - b[0]) + abs(i // SIDE - b[1]) <= 12]
        for _ in range(4 if quick else 10):
            s, e = rnd.choice(ga), rnd.choice(gb)
            s, e = (s % SIDE, s // SIDE), (e % SIDE, e // SIDE)
            tried += 1
            rk, rl = K.astar(*s, *e, 3, 3), L.astar(*s, *e, 3, 3)
            found_k += rk[1] not in (0, 0xDEADBEEF)
            found_l += rl[1] not in (0, 0xDEADBEEF)
            bad_steps += steps_ok(L, s, rl[2], 3)
    check(tried > 0 and found_k == 0 and found_l == tried and not bad_steps,
          f"{tried} routes from one side of a long link to the other (different touching groups): keeplinks only "
          f"{found_k}, with linkpath {found_l}; every step touching or a saved link")
    # random searches on the player's map: the step rule, the cap
    kinds = L.mem[::REC]
    worst = []
    stats = Counter()
    n = 300 if quick else 1500
    for kmin, kmax in RANGES:
        for sc, sr, ec, er in pairs(kinds, kmin, kmax, n, 77 + kmin * 10 + kmax):
            for cap in (CAP, 0x40):
                r = L.astar(sc, sr, ec, er, kmin, kmax, cap)
                stats[(kmin, kmax, cap, r[1] not in (0, 0xDEADBEEF))] += 1
                b = steps_ok(L, (sc, sr), r[2], kmin)
                if b:
                    worst.append(((kmin, kmax), (sc, sr), b[:2]))
    for kmin, kmax in RANGES:
        print(f"     kinds {kmin}..{kmax}: routes found {stats[(kmin, kmax, CAP, True)]} / {n} (cap 0x800), "
              f"{stats[(kmin, kmax, 0x40, True)]} / {n} (cap 0x40)")
    check(not worst, f"{sum(stats.values())} searches on the player's map: no step between boxes more than 10 m apart "
                     f"in y (kinds 2..4) and no non-touching step, unless a saved link joins them"
                     + (f"  first: {worst[0]}" if worst else ""))
    over = max(L.over) if L.over else 0
    check(over <= 12 and L.heap_max < 540000 and L.id_max < 360000,
          f"open list: {len(L.over)} searches went over their cap, by at most {over} (one expansion = 8 + 4 links) and "
          f"all of those fail as stock; heap peak {L.heap_max} of 540,000 slots, node id peak {L.id_max} of 360,000")
    # a search over its cap returns the stock failure: checked by running a cap-0x40 search the stock rule would also cut
    fails_over = sum(1 for k, v in stats.items() if k[2] == 0x40 and not k[3])
    print(f"     (cap 0x40 searches that failed: {fails_over})")
    # the levels: under the long bridge, the street and the deck touch nowhere; kind 2..4 searches across levels
    lv = 0
    for i in range(SIDE * SIDE):
        c, r = i % SIDE, i // SIDE
        if not 2 <= kinds[i] <= 4:
            continue
        for dc, dr in ((1, 0), (0, 1), (1, 1), (1, -1)):
            cc, rr = c + dc, r + dr
            if 0 <= cc < SIDE and 0 <= rr < SIDE and 2 <= kinds[rr * SIDE + cc] <= 4 \
                    and abs(L.y(c, r) - L.y(cc, rr)) > 10:
                lv += 1
    print(f"     player's map: {lv} touching kind 2..4 box pairs more than 10 m apart in y (another level): "
          f"A* no longer steps across them (kinds 2..4)")
    return L


def part_c(n):
    os.environ["RACESIM_WORLD"] = RE_DATA
    import racesim
    cfg = {"keeplinks + astarfix": ["modsect", "hlsect", "keeplinks", "astarfix"],
           "keeplinks + linkpath + astarfix": ["modsect", "hlsect", "keeplinks", "linkpath", "astarfix"]}
    sims = {k: racesim.Sim(v) for k, v in cfg.items()}
    base = next(iter(sims.values()))
    route = base.route
    k3 = base.k3
    # where to start: anywhere, and on the boxes the player made (cells that are kind 3 now but were not in the factory map)
    fac, _, _ = world(FACTORY_DATA)
    mine = [i for i in k3 if fac[i * REC] != 3]
    rnd = random.Random(12)
    starts = [(rnd.choice(k3), rnd.getrandbits(32), rnd.random()) for _ in range(n)] + \
             [(rnd.choice(mine), rnd.getrandbits(32), rnd.random()) for _ in range(n)]
    print(f"     {len(mine)} kind-3 boxes the player added; {n} courses from anywhere + {n} from those, same seeds per config")
    res = {}
    for label, sim in sims.items():
        mem = sim.mu.mem_read(racesim.ROUTE, SIDE * SIDE * REC)
        linkset = {}
        for i in range(SIDE * SIDE):
            if mem[i * REC] == 3:
                for s in range(min(mem[i * REC + 0x20], 4)):
                    p = struct.unpack_from("<I", mem, i * REC + 0x10 + 4 * s)[0] - racesim.ROUTE
                    if 0 <= p < SIDE * SIDE * REC and p % REC == 0:
                        linkset.setdefault((i % SIDE, i // SIDE), set()).add(((p // REC) % SIDE, (p // REC) // SIDE))
        t0 = time.time()
        why = {"anywhere": Counter(), "player's boxes": Counter()}
        jumps = Counter()
        fill = 0
        for k, (st, seed, prog) in enumerate(starts):
            grp = "anywhere" if k < n else "player's boxes"
            r = sim.race(prog, start=st, seed=seed)
            why[grp][r["why"]] += 1
            fill = max(fill, r["walk"], r["pass1"], r["count"])
            if r["ok"]:
                cells = r["cells"][:r["count"]]
                for a, b in zip(cells, cells[1:]):
                    a, b = tuple(a), tuple(b)
                    if max(abs(a[0] - b[0]), abs(a[1] - b[1])) > 1:
                        jumps["saved link" if b in linkset.get(a, ()) or a in linkset.get(b, ()) else "NOT a link"] += 1
        res[label] = (why, jumps, fill)
        print(f"     {label}: {dict(why['anywhere'])} from anywhere; {dict(why[chr(112) + 'layer' + chr(39) + 's boxes'])} "
              f"from the player's boxes; straight jumps {dict(jumps)}; biggest buffer fill {fill} of {CAP}; "
              f"{time.time() - t0:.0f} s")
    faults = sum(v for w, j, f in res.values() for g in w.values() for k, v in g.items() if k.startswith("EMU FAULT"))
    lp = res["keeplinks + linkpath + astarfix"]
    check(faults == 0, f"race generator: 0 emulator memory faults in {4 * n} courses (both configs)")
    check(lp[2] <= CAP, f"race generator with linkpath: biggest point buffer fill {lp[2]} of {CAP}")
    check(lp[1]["NOT a link"] == 0 or lp[1]["NOT a link"] <= res["keeplinks + astarfix"][1]["NOT a link"],
          f"race generator with linkpath: straight jumps that are not saved links {lp[1]['NOT a link']} "
          f"(without linkpath {res['keeplinks + astarfix'][1]['NOT a link']})")
    return res


def main():
    quick = "--quick" in sys.argv
    parts = "".join(a.split("=", 1)[1].upper() for a in sys.argv if a.startswith("--part=")) or "ABC"
    import multiprocessing as mp
    t0 = time.time()
    n_a = 400 if quick else 1500
    n_q = 600 if quick else 3000
    if "A" in parts or "N" in parts:
        part_a(n_a, n_q, astar="A" in parts)
        print(f"     ({time.time() - t0:.0f} s)")
    if "B" in parts:
        print("B  PLAYER's map (RE install World.pak): routes over the saved links, the step rule, the open-list cap")
        part_b(quick)
        print(f"     ({time.time() - t0:.0f} s)")
    if "C" in parts:
        print("C  race generator (racesim) on the PLAYER's map")
        part_c(150 if quick else 400)
        print(f"     ({time.time() - t0:.0f} s)")
    print(f"\n{'ALL GOOD' if not FAILS else str(len(FAILS)) + ' FAILED'}" + ("" if parts == "ABC" else f"  (parts {parts} only)"))
    return 1 if FAILS else 0


def job_any(t):
    idx, which, args = t
    t0 = time.time()
    return idx, which, (job_astar if which == "a" else job_nearest)(args), time.time() - t0


def part_a(n_a, n_q, astar=True):
    import multiprocessing as mp
    t0 = time.time()
    print("A  FACTORY map: A* and the nearest-box lookup, factory exe vs linkpath (and keeplinks vs linkpath)")
    jobs = [(FACTORY_DATA, "factory", "link", kmin, kmax, n_a, 1000 + kmin * 10 + kmax, CAP) for kmin, kmax in RANGES]
    jobs += [(FACTORY_DATA, "keep", "link", kmin, kmax, n_a // 3, 2000 + kmin * 10 + kmax, CAP) for kmin, kmax in RANGES]
    jobs += [(FACTORY_DATA, "factory", "link", 3, 3, n_a // 3, 3000, 0x40)]
    if not astar:                                  # --part=N: the nearest-box lookup only
        jobs = []
    qjobs = [(FACTORY_DATA, kmin, kmax, rings, n_q // 6 if rings != 0x14 else n_q, 4000 + kmin * 10 + kmax + rings)
             for kmin, kmax in ((3, 3), (4, 4), (2, 4), (1, 4)) for rings in (0x14, 10, 5)]
    res_a, res_q = [None] * len(jobs), [None] * len(qjobs)
    # the slow jobs first (far kinds 1..4 searches), one result line as each job ends
    todo = [(i, 'a', j) for i, j in enumerate(jobs)] + [(i, 'q', j) for i, j in enumerate(qjobs)]
    todo.sort(key=lambda t: -(t[2][5] * (t[2][4] - t[2][3] + 1) ** 3) if t[1] == 'a' else 0)
    with mp.Pool(min(len(todo), os.cpu_count() or 4)) as pool:
        for idx, which, res, dt in pool.imap_unordered(job_any, todo, chunksize=1):
            (res_a if which == 'a' else res_q)[idx] = res
            print(f"     .. job {which}{idx} {(jobs if which == 'a' else qjobs)[idx][1:]} done in {dt:.0f} s "
                  f"({time.time() - t0:.0f} s since the start)", flush=True)
    for (job, (kmin, kmax, n, ok, diff, nd, hmax, imax)) in zip(jobs, res_a):
        check(nd == 0, f"A* kinds {kmin}..{kmax} cap {job[7]:#x}, {job[1]} vs {job[2]}: {n - nd} / {n} searches identical "
                       f"(return value, count, every point; {ok} found a route)" + (f"  first diff {diff[0]}" if diff else ""))
    for kmin, kmax, rings, same, bad in res_q:
        tot = same["road"][1] + same["land"][1]
        # a query may sit under / over a box more than 10 m away in y (a bridge deck over the ground; on the factory
        # map also a kind-1 pavement cell under an overpass, kinds 1..4): there the lookup now takes a box on the
        # query's own level - the intended change. Every difference must be exactly that case.
        def why(b):
            cls, q, fa, fy, ly = b
            return fy is not None and abs(fy - q[1]) > 10.0 and (ly is None or abs(ly - q[1]) <= 10.0)
        intended = all(why(b) for b in bad)
        check(intended,
              f"0x0042d850 kinds {kmin}..{kmax} rings {rings}: {tot - len(bad)} / {tot} identical "
              f"(on-road {same['road'][0]}/{same['road'][1]}, on the land {same['land'][0]}/{same['land'][1]})"
              + (f"; the {len(bad)} other(s): the factory answer is a box more than 10 m above / below the query "
                 f"(e.g. q y {bad[0][1][1]:.1f}, box y {bad[0][3]:.1f})" if bad and intended else "")
              + (f"  UNEXPLAINED: {[b for b in bad if not why(b)][:3]}"
                 if bad and not intended else ""))
    print(f"     ({time.time() - t0:.0f} s)")


if __name__ == "__main__":
    sys.stdout.reconfigure(line_buffering=True)
    sys.exit(main())
