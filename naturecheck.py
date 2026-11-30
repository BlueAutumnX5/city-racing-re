r"""naturecheck.py - the `natureobj` extra in the REAL game code (Unicorn, 2026-11-19): the static-object manager's
draw loop 0x00453e90 run on a fake manager holding a stone, a tree, a decor piece and a plain static object; the
per-object draw 0x00452570 is replaced by a recorder (which object, its alpha +0x86c at that moment).
  - stock exe, late pass (0x600): only the decor piece; the stone / tree never offered
  - natureobj exe: the late pass is 0x660 (the site's push), the stone and tree are drawn with alpha 1, the decor piece
    keeps its own alpha, the static object is still not drawn; the early pass (0x180) is unchanged
  - registers: ebx / esi / edi / ebp kept, esp back by 4 + 4 (thiscall, 1 arg)
USAGE  py naturecheck.py"""
import struct
import sys

import racemod
import drivesim
from unicorn import UC_HOOK_CODE, UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_ESI,
                               UC_X86_REG_ESP)

OK = []
MGR = 0x026B1AA0
DRAW_ONE = 0x00452570
LOOP = 0x00453E90
OBJS = 0x08100000
KINDS = (("stone", 0x20, 0.0), ("tree", 0x40, 0.0), ("decor", 0x200, 0.37), ("static", 0x10, 0.0))


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK  ' if ok else 'FAIL'}  {label}")


def run(names):
    exe = drivesim.build(names) if names else racemod.read_backup() if hasattr(racemod, "read_backup") else None
    if exe is None:
        exe = open(racemod.BACKUP, "rb").read()
    c = drivesim.Car(exe)
    mu = c.mu
    mu.mem_map(OBJS, 0x10000, UC_PROT_ALL)
    objs = []
    for i, (name, t, alpha) in enumerate(KINDS):
        o = OBJS + 0x1000 * i
        mu.mem_write(o, bytes(0xC80))
        mu.mem_write(o + 0x9D0, struct.pack("<I", t))
        mu.mem_write(o + 0x86C, struct.pack("<f", alpha))
        mu.mem_write(MGR + 4 * i, struct.pack("<I", o))
        objs.append(o)
    mu.mem_write(MGR + 0x5000, struct.pack("<I", len(objs)))
    mu.mem_write(0x00590444, struct.pack("<I", 1))           # the draw switch the loop tests first
    mu.mem_write(DRAW_ONE, b"\xc2\x04\x00")                   # ret 4 (thiscall, one argument)
    seen = []
    mu.hook_add(UC_HOOK_CODE, lambda uc, a, s, _: seen.append(
        (uc.reg_read(UC_X86_REG_ECX), struct.unpack("<f", uc.mem_read(uc.reg_read(UC_X86_REG_ECX) + 0x86C, 4))[0])),
        begin=DRAW_ONE, end=DRAW_ONE)
    late = struct.unpack("<I", bytes(mu.mem_read(0x004217C9, 4)))[0]   # the late pass's push imm32

    def pass_(mask):
        seen.clear()
        esp = c.STACK + 0x8000
        mu.mem_write(esp, struct.pack("<II", c.RET, mask))
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, MGR)
        regs = {UC_X86_REG_EBX: 0x11111111, UC_X86_REG_ESI: 0x22222222, UC_X86_REG_EDI: 0x33333333,
                UC_X86_REG_EBP: 0x44444444}
        for r, v in regs.items():
            mu.reg_write(r, v)
        mu.emu_start(LOOP, c.RET, count=100000)
        kept = mu.reg_read(UC_X86_REG_ESP) == esp + 8 and all(mu.reg_read(r) == v for r, v in regs.items())
        drawn = {KINDS[objs.index(o)][0]: round(a, 3) for o, a in seen}
        return drawn, kept

    return late, pass_


def main():
    print("1. stock exe")
    late, p = run([])
    drawn, kept = p(late)
    check(f"late pass mask {late:#x}: drawn {drawn} (the stone and tree are never offered), regs kept {kept}",
          late == 0x600 and drawn == {"decor": 0.37} and kept)
    print("2. with natureobj")
    late, p = run(["drivetrain", "natureobj"])
    drawn, kept = p(late)
    check(f"late pass mask {late:#x}: drawn {drawn}, regs kept {kept}",
          late == 0x660 and drawn == {"stone": 1.0, "tree": 1.0, "decor": 0.37} and kept)
    drawn, kept = p(0x180)
    check(f"early pass 0x180 unchanged: drawn {drawn} (none of these four), regs kept {kept}", drawn == {} and kept)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
