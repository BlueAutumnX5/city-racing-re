r"""mapiconcheck.py - racemod `mapicons` executed in Unicorn, at the two patched sites of the HUD 0x00467eb0, with the
sprite draw 0x0045c7d0 replaced by a recorder (it needs a device). The house: passenger aboard, at the stock point,
steady (no blink test). The person: one per live pedestrian on action 5, in the same screen formula as the shops,
held at the minimap's edge past 240 m; none for other actions, an empty list, no waiters or no player car. The sprite
keeps the shop record's texture + size with the Icons.dds cell's coordinates; ebx / esi / edi / esp are kept and the
HUD goes on at 0x00468b66.
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_HOOK_CODE, UC_PROT_ALL
from unicorn.x86_const import UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP

NAMES = ["modsect", "hlsect", "mapicons"]
HUD, CAR, PEDS = 0x05800000, 0x05A00000, 0x05C00000
PLAYER, ABOARD, LIST, COUNT, WAITERS = 0x012D0C88, 0x02610284, 0x0255D1F0, 0x0255D2F0, 0x0255D2F8
TEX = 0x1234
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class W:
    def __init__(self, car=True):
        self.s = racesim.Sim(NAMES)
        self.mu = mu = self.s.mu
        for b in (HUD, CAR, PEDS):
            mu.mem_map(b, 0x20000, UC_PROT_ALL)
        self.w(PLAYER, CAR if car else 0)
        mu.mem_write(CAR + 0x1E84, struct.pack("<3f", 1000.0, 20.0, 2000.0))
        rec = bytearray(0x80)
        struct.pack_into("<I", rec, 0x70, TEX)
        struct.pack_into("<3f", rec, 0x74, 31.0, 31.0, 256.0)
        mu.mem_write(HUD + 0xA114, bytes(rec))
        self.draws = []
        mu.hook_add(UC_HOOK_CODE, self.on_draw, begin=0x0045C7D0, end=0x0045C7D0)

    def w(self, a, v):
        self.mu.mem_write(a, struct.pack("<I", v))

    def on_draw(self, uc, addr, size, data):
        esp = uc.reg_read(UC_X86_REG_ESP)
        ret = struct.unpack("<I", uc.mem_read(esp, 4))[0]
        rect = struct.unpack("<4f", uc.mem_read(esp + 4, 16))
        cols = struct.unpack("<4I", uc.mem_read(esp + 20, 16))
        spr = uc.reg_read(UC_X86_REG_ECX)
        rec = bytes(uc.mem_read(spr, 0x80))
        f = lambda o: struct.unpack_from("<f", rec, o)[0]
        self.draws.append(dict(rect=rect, cols=cols, tex=struct.unpack_from("<I", rec, 0x70)[0], size=f(0x74),
                               uv=(f(0x14), f(0x30), f(0x4C), f(0x68), f(0x18), f(0x50), f(0x34), f(0x6C))))
        uc.reg_write(UC_X86_REG_ESP, esp + 4 + 0x20)
        uc.reg_write(UC_X86_REG_EIP, ret)

    def ped(self, i, x, z, action=5):
        h = PEDS + i * 0x1000
        self.mu.mem_write(h + 0xA18, struct.pack("<3f", x, 5.0, z))
        self.w(h + 0xDA4, action)
        self.w(LIST + i * 4, h)
        self.w(COUNT, i + 1)

    def run(self, start):
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        regs = {UC_X86_REG_EBX: HUD, UC_X86_REG_ESI: 0x4444, UC_X86_REG_EDI: 7, UC_X86_REG_ESP: esp}
        for r, v in regs.items():
            mu.reg_write(r, v)
        return regs, esp

    def people(self, aboard=0):
        regs, esp = self.run(0)
        self.w(ABOARD, aboard)
        self.mu.emu_start(0x00468973, 0x00468B66, count=200000)
        return all(self.mu.reg_read(r) == v for r, v in regs.items())

    def house(self, x, y, edx):
        regs, esp = self.run(0)
        self.mu.mem_write(esp + 0x40, struct.pack("<2f", x, y))
        from unicorn.x86_const import UC_X86_REG_EDX
        self.mu.reg_write(UC_X86_REG_EDX, edx)
        self.mu.emu_start(0x00468B25, 0x00468B66, count=200000)
        return all(self.mu.reg_read(r) == v for r, v in regs.items())


def screen(dx, dz):
    return dx * 0.004 * 72 + 90, -dz * 0.004 * 68 + 600 - 85


def near(a, b):
    return all(abs(x - y) < 0.01 for x, y in zip(a, b))


def main():
    PERSON = (0.50390625, 0.50390625, 0.74609375, 0.74609375, 0.00390625, 0.00390625, 0.24609375, 0.24609375)
    HOUSE = (0.75390625, 0.75390625, 0.99609375, 0.99609375, 0.00390625, 0.00390625, 0.24609375, 0.24609375)
    print("1. the house at the passenger's destination")
    for edx, what in ((0x10, "blink phase off"), (0x150, "blink phase on")):
        g = W()
        kept = g.house(120.0, 480.0, edx)
        d = g.draws[0] if g.draws else None
        check(f"{what}: {d and d['rect']}", kept and len(g.draws) == 1 and near(d["rect"], (112, 472, 128, 488))
              and d["cols"] == (racemod.MI_HOUSE_COL,) * 4 and near(d["uv"], HOUSE) and d["tex"] == TEX and d["size"] == 31.0)

    print("2. a waiting person")
    g = W()
    g.ped(0, 1100.0, 1950.0)
    g.w(WAITERS, 1)
    kept = g.people()
    x, y = screen(100.0, -50.0)
    d = g.draws[0] if g.draws else None
    check(f"near: {d and d['rect']}", kept and len(g.draws) == 1 and near(d["rect"], (x - 8, y - 8, x + 8, y + 8))
          and d["cols"] == (racemod.MI_PERSON_COL,) * 4 and near(d["uv"], PERSON) and d["tex"] == TEX)
    g = W()
    g.ped(0, 1300.0, 2400.0)
    g.w(WAITERS, 1)
    g.people()
    k = 240.0 / 500.0
    x, y = screen(300.0 * k, 400.0 * k)
    d = g.draws[0] if g.draws else None
    check(f"500 m away: held at 240 m, same direction: {d and d['rect']}", d and near(d["rect"], (x - 8, y - 8, x + 8, y + 8)))

    print("3. the right people, and nothing else")
    g = W()
    g.ped(0, 1010.0, 2000.0, action=1)
    g.ped(1, 1020.0, 2000.0, action=5)
    g.ped(2, 1030.0, 2000.0, action=3)
    g.ped(3, 1040.0, 2000.0, action=5)
    g.w(WAITERS, 2)
    g.people()
    check(f"4 pedestrians, 2 hailing: {len(g.draws)} icons", len(g.draws) == 2)
    g = W()
    g.ped(0, 1100.0, 1950.0)
    g.w(WAITERS, 0)
    g.people()
    check("nobody counted as waiting: no icon", len(g.draws) == 0)
    g = W()
    g.w(WAITERS, 1)
    g.people()
    check("an empty list: no icon, no crash", len(g.draws) == 0)
    g = W()
    g.ped(0, 1100.0, 1950.0)
    g.w(LIST, 0)
    g.w(WAITERS, 1)
    g.people()
    check("a null list entry: no crash", len(g.draws) == 0)
    g = W(car=False)
    g.ped(0, 1100.0, 1950.0)
    g.w(WAITERS, 1)
    g.people()
    check("no player car: no icon, no crash", len(g.draws) == 0)

    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    sys.exit(0 if all(OK) else 1)


if __name__ == "__main__":
    main()
