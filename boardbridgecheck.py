r"""boardbridgecheck.py - racemod `boardbridge` (2026-11-13, player modal "Measure to the deck") executed in Unicorn.

The cave answers the race offer's bridge question (static manager 0x026b1aa0, class 0x80, a spot, ret 0xc) by the
bridge's footprint + margin instead of its ball + 60 m. A 420 m bridge (12 m deck), turned 30 degrees: spots on the
plateaus beyond its ends, beside it and under its deck, against an exact Python reference and against the game's
own 0x00453fc0 (which refuses all of them); margins 60 and 0; other classes ignored; an object without a model box
gives exactly the stock answer (random spots); callee-saved registers and `ret 0xc`; only the three race-offer calls
are re-aimed.
"""
import math
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

SMGR = 0x026B1AA0
OBJ, STK, RET = 0x08000000, 0x07900000, 0x07A00000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class Scene:
    def __init__(self, margin):
        racemod.set_boardbridge(margin)
        self.mu = mu = racesim.Sim(["modsect", "hlsect", "boardbridge"]).mu
        for a in (OBJ, STK, RET):
            mu.mem_map(a, 0x100000, UC_PROT_ALL)
        self.n = 0

    def add(self, cls, pos, yaw_deg, box=None, ball_r=None):
        """an object: matrix (right, up, forward, pos), class, model box (min, size) or none, ball centre / radius"""
        mu, a = self.mu, OBJ + 0x4000 * (self.n + 1)
        y = math.radians(yaw_deg)
        right = (math.cos(y), 0.0, -math.sin(y))
        fwd = (math.sin(y), 0.0, math.cos(y))
        mu.mem_write(a, struct.pack("<16f", *right, 0, 0, 1, 0, 0, *fwd, 0, *pos, 1))
        mu.mem_write(a + 0x9D0, struct.pack("<I", cls))
        if box:
            m = a + 0x2000
            mu.mem_write(a + 0x8A4, struct.pack("<I", m))
            mu.mem_write(m + 0x25C, struct.pack("<I", m + 0x400))
            mu.mem_write(m + 0x29C, struct.pack("<I", m + 0x410))
            mu.mem_write(m + 0x400, struct.pack("<3f", *box[0]))
            mu.mem_write(m + 0x410, struct.pack("<3f", *box[1]))
        mu.mem_write(a + 0xA18, struct.pack("<3f", *pos))
        mu.mem_write(a + 0x8B4, struct.pack("<f", ball_r or 0.0))
        mu.mem_write(SMGR + 4 * self.n, struct.pack("<I", a))
        self.n += 1
        mu.mem_write(SMGR + 0x5000, struct.pack("<I", self.n))
        return a

    def query(self, fn, point, cls=0x80, margin=60.0):
        mu = self.mu
        mu.mem_write(STK + 0x100, struct.pack("<3f", *point))
        sp = STK + 0x8000
        mu.mem_write(sp, struct.pack("<IIIf", RET, cls, STK + 0x100, margin))
        regs = {UC_X86_REG_EBX: 0x11, UC_X86_REG_ESI: 0x22, UC_X86_REG_EDI: 0x33, UC_X86_REG_EBP: 0x44}
        for r, v in regs.items():
            mu.reg_write(r, v)
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, SMGR)
        mu.emu_start(fn, RET, count=200000)
        kept = all(mu.reg_read(r) == v for r, v in regs.items()) and mu.reg_read(UC_X86_REG_ESP) == sp + 16
        return mu.reg_read(UC_X86_REG_EAX), kept


def footprint(point, pos, yaw, box):
    y = math.radians(yaw)
    right = (math.cos(y), 0.0, -math.sin(y))
    fwd = (math.sin(y), 0.0, math.cos(y))
    d = [point[k] - pos[k] for k in range(3)]
    lx = sum(d[k] * right[k] for k in range(3)) - (box[0][0] + box[1][0] / 2)
    lz = sum(d[k] * fwd[k] for k in range(3)) - (box[0][2] + box[1][2] / 2)
    ex = max(abs(lx) - box[1][0] / 2, 0.0)
    ez = max(abs(lz) - box[1][2] / 2, 0.0)
    return math.hypot(ex, ez)


# the player's two bridges as the RUNNING game holds them (re-tools\bridgeboard.py, 2026-11-13 night): matrix rows
# right / up / forward / position, model box min / size
REAL_BRIDGES = {
    "Type-02 S100 (-120, 419)": ((0.863999, 0.0, -0.503494, 0.0, -0.003251, 0.999979, -0.005579, 0.0, 0.503483,
                                  0.006457, 0.863981, 0.0, -119.942001, 11.66708, 419.019501, 1.0),
                                 ((-7.0, -19.3063, -0.4234), (14.0, 20.3503, 104.0399)), 52.24),
    "Type-05 S160 (872, -834)": ((0.941786, 0.0, 0.336213, 0.0, -0.005971, 0.999842, 0.016726, 0.0, -0.33616,
                                  -0.01776, 0.941637, 0.0, 871.763611, 17.15892, -834.013, 1.0),
                                 ((-6.6, -23.3446, -0.7398), (13.2, 30.9483, 160.4355)), 80.35),
}
NAME, CNT = 0x00569A04, 0x13D88


def board_site():
    """the board's own spot (BB_BOARD at 0x00440e6e): the stack as the game has it at its `call 0x00453d10`"""
    print("the board's own spot (0x00440e6e -> BB_BOARD), the player's two bridges as the game holds them")
    for margin in (15.0, 0.0):
        sc = Scene(margin)
        mu = sc.mu
        objs = []
        for name, (mat, box, r) in REAL_BRIDGES.items():
            a = sc.add(0x80, mat[12:15], 0.0, box=box, ball_r=r)
            mu.mem_write(a, struct.pack("<16f", *mat))
            objs.append((a, mat, box))
        mu.mem_write(0x00453D10, b"\xb8\x50\x51\x00\x00\xc2\x14\x00")   # stub: new object -> 0x5150, ret 0x14
        mgr = OBJ + 0x80000
        hits = []
        # one hook per machine for its whole life (adding / removing per run corrupted Unicorn, loopcheck 11-13)
        mu.hook_add(1 << 2, lambda uc, addr, size, ud: (hits.append(addr), uc.emu_stop())
                    if addr in (0x00440E73, RET) else None)   # UC_HOOK_CODE

        def run(pt):
            mu.mem_write(STK + 0x200, struct.pack("<3f", *pt))
            mu.mem_write(mgr + CNT, struct.pack("<I", 799))
            sp = STK + 0x8000
            mu.mem_write(sp, struct.pack("<5I", NAME, STK + 0x200, STK + 0x210, STK + 0x220, 0xFFFFFFFF)
                         + struct.pack("<II", 0xB0B, 0xED1) + bytes(0x100) + struct.pack("<I", RET))
            mu.reg_write(UC_X86_REG_ESP, sp)
            mu.reg_write(UC_X86_REG_ECX, SMGR)
            mu.reg_write(UC_X86_REG_EDI, mgr)
            mu.reg_write(UC_X86_REG_EBX, mgr + CNT)
            mu.reg_write(UC_X86_REG_ESI, 0x66)
            mu.reg_write(UC_X86_REG_EBP, 0x77)
            hits.clear()
            mu.emu_start(racemod.BB_BOARD, 0, count=200000)
            at = hits[0] if hits else None
            esp, eax = mu.reg_read(UC_X86_REG_ESP), mu.reg_read(UC_X86_REG_EAX)
            cnt = struct.unpack("<I", mu.mem_read(mgr + CNT, 4))[0]
            same = mu.reg_read(UC_X86_REG_ESI) == 0x66 and mu.reg_read(UC_X86_REG_EBP) == 0x77
            if at == 0x00440E73:   # board made: the stock call, its 5 arguments gone, the manager untouched
                return "made", eax == 0x5150 and esp == sp + 0x14 and cnt == 799 and same \
                    and mu.reg_read(UC_X86_REG_EDI) == mgr and mu.reg_read(UC_X86_REG_EBX) == mgr + CNT
            if at == RET:          # dropped: course count 0, eax 0, ebx / edi popped, the 0x100 frame + ret gone
                return "dropped", eax == 0 and cnt == 0 and esp == sp + 0x14 + 8 + 0x100 + 4 and same \
                    and mu.reg_read(UC_X86_REG_EBX) == 0xB0B and mu.reg_read(UC_X86_REG_EDI) == 0xED1
            return f"stopped at {at}", False

        def local(k, x, z):
            a, mat, box = objs[k]
            right, fwd, pos = mat[0:3], mat[8:11], mat[12:15]
            return tuple(pos[i] + right[i] * x + fwd[i] * z for i in range(3))

        def fdist(pt):
            out = []
            for a, mat, (mn, sz) in objs:
                d = [pt[i] - mat[12 + i] for i in range(3)]
                lx = sum(d[i] * mat[i] for i in range(3))
                lz = sum(d[i] * mat[8 + i] for i in range(3))
                out.append(math.hypot(max(abs(lx - mn[0] - sz[0] / 2) - sz[0] / 2, 0),
                                      max(abs(lz - mn[2] - sz[2] / 2) - sz[2] / 2, 0)))
            return min(out)

        cases = [("the player's board at the Type-02 bridge (-110.8, 8.6, 423.1)", (-110.75, 8.58, 423.09)),
                 ("that race's course start (-128.3, 15.8, 402.0) - what the old test saw", (-128.31, 15.84, 402.0)),
                 ("on the ground beside the Type-05 bridge, 3 m off its side", local(1, 9.6, 15.0)),
                 ("under the Type-05 deck, on the ground", (*local(1, 0.0, 80.0)[:1], 4.0, local(1, 0.0, 80.0)[2])),
                 ("16 m off the Type-02 side", local(0, 23.0, 50.0)),
                 ("14 m off the Type-02 side", local(0, 21.0, 50.0)),
                 ("1 m past the Type-05 far end", local(1, 0.0, 160.7)),
                 ("far from both (-300, 10, 600)", (-300.0, 10.0, 600.0))]
        print(f"margin {margin:g} m")
        for label, pt in cases:
            d = fdist(pt)
            want = "dropped" if d <= margin else "made"
            got, ok = run(pt)
            check(f"{label}: deck {d:.1f} m -> board {got}", got == want and ok)
        rel = struct.unpack("<i", mu.mem_read(racemod.BB_BOARD_SITE + 1, 4))[0]
        check("0x00440e6e jumps to BB_BOARD (was the board's call 0x00453d10)",
              mu.mem_read(racemod.BB_BOARD_SITE, 1) == b"\xe9" and racemod.BB_BOARD_SITE + 5 + rel == racemod.BB_BOARD)


def main():
    print(f"boardbridge: cave {racemod.BB_CAVE:#x}")
    pos, yaw = (500.0, 40.0, -300.0), 30.0
    box = ((-6.0, -40.0, -210.0), (12.0, 60.0, 420.0))
    along = (math.sin(math.radians(yaw)), 0.0, math.cos(math.radians(yaw)))
    side = (math.cos(math.radians(yaw)), 0.0, -math.sin(math.radians(yaw)))

    def at(a, s, h=0.0):
        return tuple(pos[k] + along[k] * a + side[k] * s for k in range(3))[:1] + (pos[1] + h,) + \
            tuple(pos[k] + along[k] * a + side[k] * s for k in range(3))[2:]

    cases = [("plateau 100 m past the end", at(310, 0), False), ("50 m past the end", at(260, 0), True),
             ("70 m past the end", at(280, 0), False), ("65 m beside the middle", at(0, 65), True),
             ("67 m beside the middle", at(0, 67), False), ("under the deck, 30 m down", at(0, 0, -30), True),
             ("plateau 100 m past the OTHER end", at(-310, 20), False), ("cliff 80 m beside, 150 m along: inside the 271 m ball", at(150, 80), False), ("corner, 40 m out diagonally", at(235, 25), True)]
    for margin in (60.0, 0.0):
        sc = Scene(margin)
        b = sc.add(0x80, pos, yaw, box=box, ball_r=211.0)
        print(f"margin {margin:g} m")
        for label, pt, want60 in cases:
            ref = footprint(pt, pos, yaw, box) <= margin
            got, kept = sc.query(racemod.BB_CAVE, pt)
            stock, _ = sc.query(0x00453FC0, pt)
            check(f"{label}: refused {bool(got)} (deck footprint {footprint(pt, pos, yaw, box):.1f} m; stock ball: "
                  f"{'refused' if stock else 'ok'})", bool(got) == ref and (got in (0, b)) and kept
                  and (margin != 60.0 or ref == want60))
        if margin == 60.0:
            exact = all(bool(sc.query(0x00453FC0, pt)[0]) == (math.dist(pt, pos) < 211.0 + 60.0) for _, pt, _ in cases)
            check("the stock ball answers exactly 'within 211 + 60 m of the middle'", exact)
            got, _ = sc.query(racemod.BB_CAVE, at(0, 0), cls=0x200)
            check("another class (decor 0x200) is not a bridge: nothing found", got == 0)

    print("no model box: the stock answer exactly")
    sc = Scene(60.0)
    rnd = random.Random(5)
    for k in range(6):
        sc.add(0x80, (rnd.uniform(-900, 900), rnd.uniform(0, 60), rnd.uniform(-900, 900)), 0.0,
               ball_r=rnd.uniform(5, 120))
    same = True
    for k in range(400):
        pt = (rnd.uniform(-1000, 1000), rnd.uniform(0, 80), rnd.uniform(-1000, 1000))
        a, kept = sc.query(racemod.BB_CAVE, pt)
        b_, _ = sc.query(0x00453FC0, pt)
        same &= a == b_ and kept
    check("400 random spots, 6 ball-only objects: cave == 0x00453fc0, registers kept", same)

    board_site()

    print("call sites")
    mu = sc.mu
    for site in racemod.BB_CALLS:
        rel = struct.unpack("<i", mu.mem_read(site + 1, 4))[0]
        check(f"{site:#x} calls the cave", site + 5 + rel == racemod.BB_CAVE)
    for site in (0x00441334, 0x0043DC19, 0x0043DCB1, 0x0043EB1E):
        rel = struct.unpack("<i", mu.mem_read(site + 1, 4))[0]
        check(f"{site:#x} (course props / AI) still the stock test", site + 5 + rel == 0x00453FC0)
    racemod.set_boardbridge(racemod.BB_MARGIN_DEFAULT)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
