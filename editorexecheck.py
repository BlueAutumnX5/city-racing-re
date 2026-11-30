r"""editorexecheck.py - the World Editor exe dry build (re-tools\viewerpatch.py with VIEWER_OUT) against the installed
Editor exe (D:\Projects Overflow\City Racing Editor\game.exe, READ ONLY): every differing byte must belong to tallland,
linkpath or objup (their .text sites, or their caves in the Editor's own .crvw section at viewerpatch.VIEW_CAVE), and
each cave must hold exactly racemod.RELOCATABLE[name](cave). Then the three proofs' key facts on the Editor image:
the K pointer, the objup byte, and the A* / nearest hooks jump into .crvw.

    editorexecheck.py <dry editor exe> [installed editor exe]"""
import hashlib
import struct
import sys
import os

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import racemod

BASE, SIZE = 0x02701000, 0x10000
CAVE = {"tallland": BASE + 0x2400, "linkpath": BASE + 0x2600, "objup": BASE + 0x2E00}
FAILS = []


def check(ok, what):
    print(("  PASS  " if ok else "  FAIL  ") + what)
    if not ok:
        FAILS.append(what)


def main():
    new = open(sys.argv[1], "rb").read()
    old = open(sys.argv[2] if len(sys.argv) > 2 else r"D:\Projects Overflow\City Racing Editor\game.exe", "rb").read()
    print(f"dry build {hashlib.sha256(new).hexdigest()[:16].upper()}  installed {hashlib.sha256(old).hexdigest()[:16].upper()}")
    check(len(new) == len(old), f"same size ({len(new):,} bytes)")
    secs = racemod.sections(new)
    check(secs == racemod.sections(old), "same section table")

    def va_of(off):
        for b, v, r, rs in secs:
            if r <= off < r + rs:
                return b + off - r
        return None
    expected = {}
    for name, cave in CAVE.items():
        for va, orig, nb, why in racemod.RELOCATABLE[name](cave):
            for i in range(len(nb)):
                expected[va + i] = (name, nb[i])
    diff = [i for i in range(min(len(new), len(old))) if new[i] != old[i]]
    stray = [(i, va_of(i)) for i in diff if va_of(i) not in expected]
    by = {}
    for i in diff:
        v = va_of(i)
        if v in expected:
            by[expected[v][0]] = by.get(expected[v][0], 0) + 1
    print(f"     {len(diff)} differing bytes: " + ", ".join(f"{k} {v}" for k, v in sorted(by.items())))
    check(not stray, "every differing byte is a tallland / linkpath / objup byte"
          + (f"  stray: {[(hex(i), hex(v) if v else None) for i, v in stray[:8]]}" if stray else ""))
    wrong = [hex(v) for v, (n, b) in expected.items() if racemod.read_at(new, v, 1)[0] != b]
    check(not wrong, f"all {len(expected)} bytes of the three extras are in the dry build exactly as built"
          + (f"  wrong at {wrong[:8]}" if wrong else ""))
    unpatched = [hex(v) for v, (n, b) in expected.items() if racemod.read_at(old, v, 1)[0] == b and b != 0]
    print(f"     ({len(unpatched)} of those non-zero bytes already equal in the installed exe: jmp padding etc.)")
    kp = struct.unpack("<I", racemod.read_at(new, 0x0043091E, 4))[0]
    check(kp == CAVE["tallland"] + 0xF0 and struct.unpack("<f", racemod.read_at(new, kp, 4))[0] == 6.0
          and struct.unpack("<I", racemod.read_at(old, 0x0043091E, 4))[0] == 0x00568594,
          f"tallland: u32 at 0x0043091E = {kp:#x} -> 6.0 (installed: 0x568594 = not patched)")
    check(racemod.read_at(new, 0x004296E2, 1) == b"\xE9" and racemod.read_at(old, 0x004296E2, 1) == b"\x0F",
          "objup: byte at 0x004296E2 = 0xE9 (installed 0x0F)")
    for site in (0x0042D4BF, 0x0042D758, 0x0042D850, 0x0042D8F5, 0x0042D9E3, 0x0042BD02, 0x004296E2):
        b = racemod.read_at(new, site, 5)
        tgt = site + 5 + struct.unpack("<i", b[1:])[0]
        check(b[0] == 0xE9 and BASE <= tgt < BASE + SIZE, f"0x{site:08X}: jmp {tgt:#x} (into .crvw)")
    # the keeplinks hook linkpath relies on is there (viewerpatch's own 0x42BE3F)
    b = racemod.read_at(new, 0x0042BE3F, 5)
    check(b[0] == 0xE9, "keeplinks hook 0x0042BE3F present (linkpath needs the saved links)")
    print(f"\n{'ALL GOOD' if not FAILS else str(len(FAILS)) + ' FAILED'}")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
