r"""smokecheck.py - racemod `tyresmoke` (Milestone 3 #11) executed in Unicorn: the cave at 0x00439394 (the car's
wheel loop, before the dust check) and the game's REAL dirt-dust method 0x0041d650 on the real particle manager
0x026c3500 (zero-initialised in the image, as at start).

Since 2026-11-07 the puff IS the dirt dust (player: the borrowed engine smoke 0x0041d6b0 looked red-black; options
modal "Dirt dust, asphalt colour", "Same as dirt dust"). So the proof is a comparison: the STOCK dust code
(0x00439394..0x00439508, no tyresmoke) for a dirt slide and the new cave for an asphalt slide, same car, same speed,
same light: every field of the two dust records equal except
  - the height (the stock dust asks the map for the ground - 0 in the empty emulated map - the cave uses the tyre's
    contact point, right on bridges too),
  - the colour: light x SM_RGB (+ the game's own random lift, the same on R G B) instead of light x (0.40 0.30 0.10),
  - the alpha: SM_A instead of 0.5 - surface;
nothing in the engine-smoke pool. A puff exactly when a wheel is down, sliding (skidInfo < 0.4), on a paved surface
([car+0x81c0] >= 0.5: sparks from there up, dust below, 0 = no road at all), the car > 15 km/h forward and its timer
> 0.1 s; then the timer reset, xmm4 = 0 again, ebx / ebp / esi / edi / esp unchanged, and the stock dust check
reached (0x0043939c with xmm0 = the surface value).
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI, UC_X86_REG_ESI, UC_X86_REG_ESP,
                               UC_X86_REG_XMM0, UC_X86_REG_XMM4)

NAMES = ["modsect", "hlsect", "linger", "tyresmoke"]   # tyresmoke needs linger (11-13)
STOCK = ["modsect", "hlsect"]
CAR, INFO, TIMERS, WHEEL = 0x05800000, 0x05900000, 0x05A00000, 0x05B00000
MGR = 0x026C3500
DUST_N, DUST_REC = MGR + 0xC628, MGR + 0x6628        # dust: count, records (0x60 bytes)
SMOKE_N = MGR + 0x13E30                              # the engine smoke's count: must stay 0
LIGHT = 0x02648268
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def run(names=NAMES, surface=0.8, skid=0.1, kmh=64.0, timer=0.2, contact=1, wheel=2, light=0.8, end=0x0043939C):
    s = racesim.Sim(names)
    mu = s.mu
    for a in (CAR, INFO, TIMERS, WHEEL):
        mu.mem_map(a, 0x10000, UC_PROT_ALL)
    car = CAR - 0x7000                                   # car + 0x7f70 / 0x814c / 0x81c0 inside the mapped block
    mu.mem_map(car & ~0xFFF, 0x7000, UC_PROT_ALL)
    mu.mem_write(car + 0x81C0, struct.pack("<f", surface))
    mu.mem_write(car + 0x7F70, struct.pack("<f", kmh))
    mu.mem_write(car + 0x814C, struct.pack("<f", 3.0))
    mu.mem_write(car + 0xC20, struct.pack("<3f", 10.0, -2.0, 4.0))
    mu.mem_write(LIGHT, struct.pack("<f", light))
    mu.mem_write(INFO + 0x10, struct.pack("<3f", 100.0, 7.5, -20.0))
    mu.mem_write(INFO + 0x114, struct.pack("<f", skid))
    mu.mem_write(WHEEL + 0x28, struct.pack("<3f", 100.0, 7.5, -20.0))   # the stock dust's own wheel position
    ebx = TIMERS + 0x100
    mu.mem_write(ebx - 0x10, struct.pack("<f", timer))
    esp = racesim.STACK + 0xF0000
    mu.mem_write(esp + 0x14, struct.pack("<I", INFO))
    mu.mem_write(esp + 0x64 + 4 * wheel, struct.pack("<I", contact))
    regs = {UC_X86_REG_EDI: car, UC_X86_REG_EBX: ebx, UC_X86_REG_EBP: wheel, UC_X86_REG_ESI: WHEEL,
            UC_X86_REG_ESP: esp}
    for r, v in regs.items():
        mu.reg_write(r, v)
    mu.reg_write(UC_X86_REG_XMM4, 0)
    mu.emu_start(0x00439394, end, count=400000)
    u32 = lambda a: struct.unpack("<I", mu.mem_read(a, 4))[0]
    rec = bytes(mu.mem_read(racemod.LG_POOL if "linger" in names else DUST_REC, 0x60))   # linger moves the pool
    kept = all(mu.reg_read(r) == v for r, v in regs.items()) and mu.reg_read(UC_X86_REG_XMM4) == 0
    xmm0 = struct.unpack("<f", struct.pack("<I", mu.reg_read(UC_X86_REG_XMM0) & 0xFFFFFFFF))[0]
    t_after = struct.unpack("<f", mu.mem_read(ebx - 0x10, 4))[0]
    return dict(n=u32(DUST_N), smoke=u32(SMOKE_N), rec=rec, kept=kept and abs(xmm0 - surface) < 1e-6, t=t_after)


def floats(rec, a, b):
    return [struct.unpack_from("<f", rec, o)[0] for o in range(a, b, 4)]


def main():
    rgb, alpha = racemod.SM_RGB, racemod.SM_A
    print("1. the asphalt puff is the dirt dust, field by field (light 0.8)")
    ref = run(STOCK, surface=0.3, end=0x00439508)
    new = run()
    check(f"the stock dust ran for the dirt slide (count {ref['n']}) and the cave made one dust puff "
          f"(count {new['n']}), nothing in the engine smoke ({new['smoke']})",
          ref["n"] == 1 and new["n"] == 1 and new["smoke"] == 0 and ref["smoke"] == 0)
    same = [o for o in range(0, 0x40, 4) if o not in (0x08, 0x2C, 0x34)]
    diff = [o for o in same if new["rec"][o:o + 4] != ref["rec"][o:o + 4]]
    check(f"every field the same as the dirt dust but the height, colour, life and size (velocity, growth, "
          f"spin ...): differing {[hex(o) for o in diff]}", not diff)
    life = struct.unpack_from("<I", new["rec"], 0x2C)[0]
    size_k = struct.unpack_from("<f", new["rec"], 0x34)[0] / struct.unpack_from("<f", ref["rec"], 0x34)[0]
    check(f"life = the smoke key (12 s, linger) and size x{size_k:.3f} (= {racemod.SM_SIZE_K / 0.25:g}, 11-13 \"20% bigger\")",
          life == racemod.LG_SMOKE_BITS and abs(size_k - racemod.SM_SIZE_K / 0.25) < 1e-4)
    check(f"position: the tyre's contact point {floats(new['rec'], 4, 0x10)}",
          floats(new["rec"], 4, 0x10) == [100.0, 7.5, -20.0])
    ref_c, new_c = floats(ref["rec"], 0x40, 0x50), floats(new["rec"], 0x40, 0x50)
    lift = ref_c[0] - 0.8 * 0.4                          # the game's random lift, read off the stock dust
    want = [0.8 * c + lift for c in rgb] + [alpha]
    check(f"colour: dust {[round(x, 3) for x in ref_c]} -> smoke {[round(x, 3) for x in new_c]} "
          f"(light x {rgb} + the same lift {lift:.3f}, alpha {alpha})",
          all(abs(a - b) < 1e-5 for a, b in zip(new_c, want)) and abs(ref_c[3] - (0.5 - 0.3)) < 1e-6)
    check("the second colour copy (+0x50) the same", new["rec"][0x40:0x50] == new["rec"][0x50:0x60])
    check(f"timer reset ({new['t']}), xmm4 = 0, registers kept, on to the stock dust check with xmm0 = the surface",
          new["t"] == 0.0 and new["kept"])
    dark = run(light=0.1)
    c = floats(dark["rec"], 0x40, 0x50)
    check(f"at night (light 0.1) it dims like the dust, floor 0.25: {[round(x, 3) for x in c]}",
          abs(c[0] - (0.25 * rgb[0] + lift)) < 1e-5 and abs(c[3] - alpha) < 1e-6)
    edge = run(surface=0.5)
    check(f"exactly on the line (0.5): a puff ({edge['n']})", edge["n"] == 1 and edge["kept"])
    print("2. no puff otherwise (and nothing else changes)")
    for label, kw in (("dirt road (the dust's 0..0.5 range)", dict(surface=0.3)),
                      ("just under the line (0.499)", dict(surface=0.499)),
                      ("no road anywhere near (surface 0)", dict(surface=0.0)),
                      ("gripping (skid 0.6: only a tyre mark)", dict(skid=0.6)),
                      ("slow (10 km/h)", dict(kmh=10.0)),
                      ("reversing (-40 km/h)", dict(kmh=-40.0)),
                      ("too soon after the last puff (0.05 s)", dict(timer=0.05)),
                      ("the wheel in the air", dict(contact=0))):
        r = run(**kw)
        check(f"{label}: no puff, timer kept ({r['t']:g})",
              r["n"] == 0 and r["smoke"] == 0 and r["kept"] and abs(r["t"] - kw.get("timer", 0.2)) < 1e-6)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
