r"""overlaycheck.py - racemod `overlay` + `hudkey` (G: everything -> no stats -> clean picture, 2026-11-13) executed in
Unicorn, on the game's REAL code.

The real window procedure 0x00456610 gets WM_KEYDOWN 'G' (with the player's drivetrain key door in front, like the
game); the real overlay gate 0x0040264a, the race arrow's entry 0x0045ea60 and the driving HUD's gate 0x0046b3b1
decide draw / skip. Checks: everything shows at start; G cycles 3 steps (2 without the overlay extra); a held G
(auto-repeat), G typed into a menu name field and other keys change nothing; Debug out keeps the stock wireframe key;
a menu still skips the HUD parts; the arrow's stock code runs on when shown (and its stack is right when hidden);
Panini's own arrow call goes through the same gate; the window procedure returns 0 with `ret 0x10`; without the
extras the stock gates are untouched.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_HOOK_CODE, UC_PROT_ALL
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP

BASE = racemod.LEVELS[7][1] + ["slack", "dataslack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein",
                               "spawnreach", "view", "racers", "shadows", "modsect", "hlsect", "drivetrain", "hudfix"]
DEBUG, STATE = 0x012D0C90, 0x012D0C84
RET, STK, HUD = 0x0BADF000, 0x0BB00000, 0x0BC00000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class W:
    def __init__(self, extras):
        self.s = racesim.Sim(BASE + extras)
        self.mu = mu = self.s.mu
        mu.mem_map(RET, 0x1000, UC_PROT_ALL)
        mu.mem_map(STK, 0x10000, UC_PROT_ALL)
        mu.mem_map(HUD, 0x10000, UC_PROT_ALL)
        self.hit = set()
        for a in (0x00456949, 0x00454A80):
            mu.hook_add(UC_HOOK_CODE, self._mark, begin=a, end=a)
        self.w(DEBUG, 0)
        self.w(STATE, 0)

    def _mark(self, mu, addr, size, _):
        self.hit.add(addr)
        if addr == 0x00456949:          # the stock wireframe call: don't run the renderer, just return 0
            mu.reg_write(UC_X86_REG_EIP, 0x00456953)
            mu.reg_write(UC_X86_REG_EAX, 0)
        if addr == 0x00454A80:          # the game's key bookkeeping (cdecl, one arg): skipped
            esp = mu.reg_read(UC_X86_REG_ESP)
            mu.reg_write(UC_X86_REG_ESP, esp + 4)
            mu.reg_write(UC_X86_REG_EIP, struct.unpack("<I", mu.mem_read(esp, 4))[0])

    def w(self, a, v):
        self.mu.mem_write(a, struct.pack("<I", v))

    def r(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def key(self, vk, repeat=False):
        mu = self.mu
        sp = STK + 0x8000
        lparam = 0x00220001 | (0x40000000 if repeat else 0)
        mu.mem_write(sp, struct.pack("<5I", RET, 0x1234, 0x100, vk, lparam))
        mu.reg_write(UC_X86_REG_ESP, sp)
        self.hit.clear()
        mu.emu_start(0x00456610, RET, count=5000)
        return mu.reg_read(UC_X86_REG_EAX), mu.reg_read(UC_X86_REG_ESP) - sp

    def stats(self):
        mu = self.mu
        mu.reg_write(UC_X86_REG_ESP, STK + 0x8000)
        mu.emu_start(0x0040264A, 0, count=5)
        return {0x0040265B: True, 0x00402E5D: False}[mu.reg_read(UC_X86_REG_EIP)]

    def arrow(self):
        """True = the arrow's stock code runs on (stopped at 0x0045ea66 with edx = the player car)"""
        mu = self.mu
        sp = STK + 0x7000
        mu.mem_write(sp, struct.pack("<I", RET))
        mu.reg_write(UC_X86_REG_ESP, sp)
        self.w(0x012D0C88, 0x05550000)
        mu.emu_start(0x0045EA60, 0x0045EA66, count=10)
        eip = mu.reg_read(UC_X86_REG_EIP)
        if eip == RET:
            assert mu.reg_read(UC_X86_REG_ESP) == sp + 4, "hidden arrow: ret pops only its return address"
            return False
        assert eip == 0x0045EA66 and mu.reg_read(UC_X86_REG_ESP) == sp
        from unicorn.x86_const import UC_X86_REG_EDX
        assert mu.reg_read(UC_X86_REG_EDX) == 0x05550000, "edx = [0x012d0c88] as the stock code left it"
        return True

    def parts(self, menu=0):
        """True = the driving HUD's parts draw (0x0046b3ba), False = skipped (0x0046b3f9)"""
        mu = self.mu
        self.w(HUD + 0xD8D8, menu)
        mu.reg_write(UC_X86_REG_ESI, HUD)
        mu.reg_write(UC_X86_REG_ESP, STK + 0x8000)
        stop = mu.hook_add(UC_HOOK_CODE, lambda m, a, sz, _: m.emu_stop(), begin=0x0046B3BA, end=0x0046B3BA)
        stop2 = mu.hook_add(UC_HOOK_CODE, lambda m, a, sz, _: m.emu_stop(), begin=0x0046B3F9, end=0x0046B3F9)
        mu.emu_start(0x0046B3B1, 0, count=20)
        mu.hook_del(stop)
        mu.hook_del(stop2)
        eip = mu.reg_read(UC_X86_REG_EIP)
        return {0x0046B3BA: True, 0x0046B3F9: False}[eip]

    def view(self):
        return (self.stats(), self.parts(), self.arrow())


def main():
    print("overlay + hudkey (G):")
    t = W(["overlay", "hudkey"])
    check("start: stats, HUD and arrow all show", t.view() == (True, True, True))
    eax, dsp = t.key(0x47)
    check(f"G 1: stats hide, HUD + arrow stay (wndproc returns {eax}, ret 0x10)",
          t.view() == (False, True, True) and eax == 0 and dsp == 0x14)
    check("  the drivetrain key door still ran first (the game's key bookkeeping reached)", 0x00454A80 in t.hit)
    t.key(0x47, repeat=True)
    check("holding G (auto-repeat) changes nothing", t.view() == (False, True, True))
    t.key(0x47)
    check("G 2: clean picture - no stats, no HUD parts, no arrow", t.view() == (False, False, False))
    check("  the pause menu path (0x0046b3f9 -> 0x0046a7e0) is where the skip lands", not t.parts())
    t.key(0x47)
    check("G 3: everything back", t.view() == (True, True, True))
    for vk in (0x46, 0x43, 0x58, 0x5A, 0x53, 0x41, 0x51, 0x45):
        t.key(vk)
    check("F / C / X / Z / S / A / Q / E leave it", t.view() == (True, True, True))
    t.w(STATE, 1)
    t.key(0x47)
    check("G typed into a menu name field changes nothing", t.view() == (True, True, True))
    t.w(STATE, 0)
    t.w(DEBUG, 1)
    t.key(0x47)
    check("Debug out on: G is the stock wireframe key, nothing hides", 0x00456949 in t.hit and t.r(racemod.HK_STEP) == 0)
    t.w(DEBUG, 0)
    check("a menu still skips the HUD parts", not t.parts(menu=1))
    for _ in range(3 * 4):
        t.key(0x47)
    check("12 presses later: back at the start (3-step cycle)", t.view() == (True, True, True))

    p = W(["overlay", "hudkey", "panini"])
    p.key(0x47)
    p.key(0x47)
    call = p.r(racemod.PAN_CODE)  # noqa: just proves the panini build loaded
    p.mu.mem_write(STK + 0x7000, struct.pack("<I", RET))
    check("Panini build: the arrow's entry gate hides it too", not p.arrow() and p.view() == (False, False, False))

    n = W(["hudkey"])
    check("hudkey without the overlay: HUD shows, stock overlay gate (Debug out off) = no stats",
          n.view() == (False, True, True))
    n.key(0x47)
    check("  G 1: clean picture at once (2-step cycle)", n.view() == (False, False, False))
    n.key(0x47)
    check("  G 2: HUD back", n.view() == (False, True, True))

    o = W(["overlay"])
    o.key(0x47)
    check("overlay without hudkey: stats stay, G does nothing", o.view() == (True, True, True) and not o.hit - {0x00454A80})

    s = W([])
    check("no extras: stock gate, Debug out off -> no overlay; HUD + arrow draw", s.view() == (False, True, True))
    s.w(DEBUG, 1)
    check("no extras: Debug out on -> overlay", s.stats())
    s.w(DEBUG, 0)
    s.key(0x47)
    check("no extras: G does nothing without Debug out", 0x00456949 not in s.hit and s.view() == (False, True, True))
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
