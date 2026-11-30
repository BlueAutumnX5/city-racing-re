r"""tallcheck.py - proof for racemod's `tallland` extra (2026-11-12), in Unicorn, with the game's OWN code.

    tallcheck.py [patched game.exe]

The patched image is a racemod DRY build (RACEMOD_DRY_OUT=... racemod.py setup <dry json with tallland>); without an
argument the script builds one in memory from the pristine baseline (racemod.BACKUP) + modsect, hlsect, tallland.
The factory image is racemod.BACKUP. Nothing is written anywhere; both World paks are only read.

  A  heightfield: the PATCHED 0x00430912..0x0043093b computes maxHeight and pushes the ctor's arguments; the script stops
     at the call, runs the ctor 0x00525b10 with exactly those arguments, setLocalScaling (4,1,4) and getAabb (origin
     -2,0,2): Y must be +-241 (factory +-81).
  B  wheels: btDefaultVehicleRaycaster::castRay 0x00538400 -> rayTest 0x0051e8f0 against that heightfield, built from the
     PLAYER's AltitudeMap (RE install World.pak, rows reversed like 0x004308a0): the six cliff / bridge spots must hit at
     their ground height, the shipped 80 m spot must hit at the SAME height as the factory exe, and 400 random spots under
     80 m must give bit-identical hits patched vs factory.
  C  GetExactAltitude 0x0042b9c0 on the map object 0x012d0ce0 (+0x100 2400, +0x104 600, +0x110 4, +0x114 80, +0x215c the
     heights): MessageBoxA (IAT 0x005681d8) and its wrapper 0x004557e0 are hooked and counted. Patched: 89 m (Cliff A) and a
     300 m hill return their height, a 500 m hill (above the 480 m ray) returns the bilinear land height, and the MessageBox
     is NEVER reached. Factory, for contrast: the 300 m and 500 m hills reach the MessageBox and return 0. 2000 random spots
     on the player's map and 2000 on the factory map: patched = factory within 1e-3 m, no MessageBox.
  D  the dry build differs from the factory exe at tallland's 4 + 1 + 3 sites only inside .text (plus its .crhl cave + K).
  E  (2026-11-19) the land part's view-test corners: the REAL 0x00428f30 on fake parts, factory vs patched: the 8 corners'
     x / z identical, their y 0 / 80 (factory) and -40 / 260 (patched), and min, max, size, centre, radius bit-identical
     (part streaming, land LOD and the distance tests read those)."""
import math
import os
import random
import struct
import sys

from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX, UC_X86_REG_ESI, UC_X86_REG_EBP,
                               UC_X86_REG_EIP)

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import crpak
import racemod

RE_DATA = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"
FACTORY_DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
IMG, STOP, HEAP, TEB = 0x00400000, 0x00001000, 0x10000000, 0x20000000
THIS = 0x012D0CE0
MSGBOX_IAT, MSG_WRAP, MSG_STUB = 0x005681D8, 0x004557E0, 0x00002000
FAILS = []


RAN = []


def check(ok, what):
    print(("  PASS  " if ok else "  FAIL  ") + what)
    RAN.append(bool(ok))
    if not ok:
        FAILS.append(what)


def alt_map(data_dir):
    e, _, p, _ = crpak.load_archive(data_dir, "World")
    files = {n: pl for (n, _, _), pl in zip(e, p)}
    return files["Data/Landscape/AltitudeMap.dat"]


def patched_image(path):
    if path:
        return open(path, "rb").read()
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "tallland"):
        for va, orig, new, _ in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


class Emu:
    def __init__(self, exe):
        self.exe = exe
        mu = self.mu = Uc(UC_ARCH_X86, UC_MODE_32)
        secs = racemod.sections(exe)
        end = max(b + max(v, rs) for b, v, _, rs in secs)
        mu.mem_map(IMG, (end - IMG + 0xFFFF) & ~0xFFFF)
        mu.mem_write(IMG, exe[:0x1000])
        for b, v, r, rs in secs:
            mu.mem_write(b, exe[r:r + rs])
        mu.mem_map(0, 0x10000)
        mu.mem_map(HEAP, 0x800000)
        mu.mem_map(TEB, 0x1000)                         # (none of the code run here touches fs:)
        mu.mem_write(TEB, struct.pack("<I", 0xFFFFFFFF))
        # MessageBoxA: the IAT slot points at a `ret 0x10` stub that counts; the game's wrapper is counted and skipped
        mu.mem_write(MSG_STUB, b"\xC2\x10\x00")
        mu.mem_write(MSGBOX_IAT, struct.pack("<I", MSG_STUB))
        self.msgbox = self.wrapper = 0
        mu.hook_add(UC_HOOK_CODE, self._msgbox, begin=MSG_STUB, end=MSG_STUB)
        mu.hook_add(UC_HOOK_CODE, self._wrapper, begin=MSG_WRAP, end=MSG_WRAP)

    def _msgbox(self, mu, a, s, _):
        self.msgbox += 1

    def _wrapper(self, mu, a, s, _):
        self.wrapper += 1
        esp = mu.reg_read(UC_X86_REG_ESP)
        mu.reg_write(UC_X86_REG_EAX, 1)
        mu.reg_write(UC_X86_REG_ESP, esp + 4)                    # cdecl: the caller pops the 3 arguments
        mu.reg_write(UC_X86_REG_EIP, struct.unpack("<I", mu.mem_read(esp, 4))[0])

    def call(self, fn, ecx, args, esi=None):
        mu = self.mu
        sp = HEAP + 0x100000
        blob = struct.pack("<I", STOP) + b"".join(struct.pack("<I", a) if isinstance(a, int) else struct.pack("<f", a)
                                                  for a in args)
        sp -= len(blob)
        mu.mem_write(sp, blob)
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, ecx)
        if esi is not None:
            mu.reg_write(UC_X86_REG_ESI, esi)
        mu.emu_start(fn, STOP, count=50_000_000)
        return mu.reg_read(UC_X86_REG_EAX)

    def u32(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def f32(self, a, n=1):
        v = struct.unpack(f"<{n}f", self.mu.mem_read(a, 4 * n))
        return v if n > 1 else v[0]

    # ---- A: the game's own heightfield set-up, arguments from the image's own 0x00430912..0x0043093b
    def heightfield(self, alt_file):
        mu = self.mu
        mp, shape, data = HEAP + 0x400000, HEAP + 0x180000, HEAP + 0x200000   # map stand-in, shape, heights
        mu.mem_write(mp + 0x114, struct.pack("<f", 80.0))                    # Max altitude (LandscapeData.obj)
        mu.mem_write(data, b"".join(alt_file[(599 - j) * 2400:(600 - j) * 2400] for j in range(600)))
        sp = HEAP + 0x0F0000
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ESI, mp)
        mu.reg_write(UC_X86_REG_EAX, shape)
        mu.reg_write(UC_X86_REG_EBP, data)
        mu.emu_start(0x00430912, 0x0043093B)
        sp = mu.reg_read(UC_X86_REG_ESP)
        args = struct.unpack("<IIIfIII", mu.mem_read(sp, 28))
        assert mu.reg_read(UC_X86_REG_ECX) == shape
        mu.mem_write(sp - 4, struct.pack("<I", STOP))                        # the call itself, into the real ctor
        mu.reg_write(UC_X86_REG_ESP, sp - 4)
        mu.emu_start(0x00525B10, STOP, count=10_000_000)
        vt = self.u32(shape)
        vec = HEAP + 0x170000
        mu.mem_write(vec, struct.pack("<4f", 4.0, 1.0, 4.0, 0.0))
        self.call(self.u32(vt + 0x14), shape, [vec])
        tr, amin, amax = HEAP + 0x171000, HEAP + 0x172000, HEAP + 0x172100
        mu.mem_write(tr, struct.pack("<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -2.0, 0.0, 2.0, 0))
        self.call(self.u32(vt + 0x4), shape, [tr, amin, amax])
        # a fake world of one collision object for castRay (as investigations\...\inv_cliff\uc_ray.py)
        obj = HEAP + 0x160000
        mu.mem_write(obj, bytes(0x200))
        mu.mem_write(obj + 4, struct.pack("<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -2.0, 0.0, 2.0, 0))
        handle = HEAP + 0x161000
        mu.mem_write(handle, struct.pack("<IHH", 0, 1, 0xFFFF) + bytes(0x40))
        mu.mem_write(obj + 0xa4, struct.pack("<II", handle, shape))
        mu.mem_write(obj + 0xcc, struct.pack("<I", 1))
        world, arr = HEAP + 0x150000, HEAP + 0x151000
        mu.mem_write(world, bytes(0x100))
        mu.mem_write(arr, struct.pack("<I", obj))
        mu.mem_write(world + 8, struct.pack("<I", 1))
        mu.mem_write(world + 0x10, struct.pack("<I", arr))
        self.rc = HEAP + 0x140000
        mu.mem_write(self.rc, struct.pack("<II", 0x569110, world))
        return args, self.f32(amin, 3), self.f32(amax, 3)

    def cast(self, frm, to):
        pf, pt, res = HEAP + 0x130000, HEAP + 0x130100, HEAP + 0x130200
        self.mu.mem_write(pf, struct.pack("<4f", *frm, 0))
        self.mu.mem_write(pt, struct.pack("<4f", *to, 0))
        self.mu.mem_write(res, bytes(0x40))
        hit = self.call(0x00538400, self.rc, [pf, pt, res])
        return self.f32(res + 4) if hit else None

    # ---- C: GetExactAltitude on the map object
    def set_land(self, alt_file):
        mu = self.mu
        mu.mem_write(THIS + 0x100, struct.pack("<fI", 2400.0, 600))
        mu.mem_write(THIS + 0x110, struct.pack("<ff", 4.0, 80.0))
        mu.mem_write(THIS + 0x215C, alt_file)

    def exact(self, x, z):
        p = HEAP + 0x120000
        self.mu.mem_write(p, struct.pack("<3f", x, 0.0, z))
        self.call(0x0042B9C0, THIS, [p])
        # the result is on the x87 stack: read it back with a tiny fstp stub
        stub = HEAP + 0x110000
        self.mu.mem_write(stub, b"\xD9\x1D" + struct.pack("<I", HEAP + 0x110100) + b"\xC3")   # fstp dword [..]; ret
        sp = HEAP + 0x100000 - 4
        self.mu.mem_write(sp, struct.pack("<I", STOP))
        self.mu.reg_write(UC_X86_REG_ESP, sp)
        self.mu.emu_start(stub, STOP)
        return self.f32(HEAP + 0x110100)


def land_tri(hm, x, z):
    """the triangle-plane height GetExactAltitude computes (split (r+1,c)-(r,c+1)), from uc_ray.py"""
    c, r = (x + 1200) / 4.0, (1200 - z) / 4.0
    c0, r0 = int(math.floor(c)), int(math.floor(r))
    fx, fz = c - c0, r - r0
    h = lambda rr, cc: hm[min(max(rr, 0), 599) * 600 + min(max(cc, 0), 599)]
    a, b, d, e = h(r0, c0), h(r0, c0 + 1), h(r0 + 1, c0), h(r0 + 1, c0 + 1)
    if fx + fz <= 1:
        return a + (b - a) * fx + (d - a) * fz
    return e + (d - e) * (1 - fx) + (b - e) * (1 - fz)


def bilinear(hm, x, z):
    """crworld terrain::height (the miss path's blend)"""
    fx = min(max((x + 1200.0) / 4.0, 0.0), 598.999)
    fz = min(max((1200.0 - z) / 4.0, 0.0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    at = lambda rr, cc: hm[rr * 600 + cc]
    a = at(r, c) * (1 - u) + at(r, c + 1) * u
    b = at(r + 1, c) * (1 - u) + at(r + 1, c + 1) * u
    return a * (1 - v) + b * v


PROBES = [
    ("shipped map maximum (600,672), 80.000 m", 600.0, 672.0),
    ("long-bridge top end", 1046.291, 783.959),
    ("Cliff B plateau centre", 1022.9, 820.6),
    ("Cliff A top (876,836)", 876.0, 836.0),
    ("Type-04 end on Cliff A", 921.22, 829.05),
    ("Type-04 start on Cliff B", 985.787, 820.473),
    ("Cliff A wall, 82.5 m vertex", None, None),
]


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else None
    pexe = patched_image(path)
    fexe = open(racemod.BACKUP, "rb").read()
    print(f"patched image: {path or 'built in memory (modsect, hlsect, tallland)'}")
    alt_re, alt_fac = alt_map(RE_DATA), alt_map(FACTORY_DATA)
    H = struct.unpack("<360000f", alt_re)
    HF = struct.unpack("<360000f", alt_fac)
    # the 82.5 m wall vertex (a spot just over the old 81 m ceiling)
    best = min(((abs(H[r * 600 + c] - 82.5), c, r) for r in range(80, 130) for c in range(500, 580)))
    PROBES[-1] = (PROBES[-1][0], 4 * best[1] - 1200.0, 1200.0 - 4 * best[2])

    print("A  terrain collision box (the image's own maxHeight, the real ctor + getAabb)")
    P, F = Emu(pexe), Emu(fexe)
    pa, pmin, pmax = P.heightfield(alt_re)
    fa, fmin, fmax = F.heightfield(alt_re)
    print(f"     patched: ctor({pa[0]}, {pa[1]}, data, maxHeight {pa[3]:g}, {pa[4]}, {pa[5]}, {pa[6]})  AABB y {pmin[1]:g} .. {pmax[1]:g}")
    print(f"     factory: ctor({fa[0]}, {fa[1]}, data, maxHeight {fa[3]:g}, {fa[4]}, {fa[5]}, {fa[6]})  AABB y {fmin[1]:g} .. {fmax[1]:g}")
    check(abs(pa[3] - 480.0) < 1e-6 and abs(pmin[1] + 241) < 1e-4 and abs(pmax[1] - 241) < 1e-4,
          "patched: maxHeight 480, box Y -241 .. +241")
    check(abs(fa[3] - 160.0) < 1e-6 and abs(fmin[1] + 81) < 1e-4 and abs(fmax[1] - 81) < 1e-4,
          "factory (control): maxHeight 160, box Y -81 .. +81")
    check(pa[:3] == fa[:3] and pa[4:] == fa[4:] and pmin[0] == fmin[0] and pmax[2] == fmax[2],
          "every other ctor argument and the X / Z extent identical")

    print("B  wheel rays (castRay 0x00538400) on the player's map")
    for name, x, z in PROBES:
        g = land_tri(H, x, z)
        for up, down in ((0.6, 0.3), (1.0, 1.0)):
            hp = P.cast((x, g + up, z), (x, g - down, z))
            hf = F.cast((x, g + up, z), (x, g - down, z))
            shipped = name.startswith("shipped")
            ok = hp is not None and abs(hp - g) < 2e-3 and (not shipped or hp == hf)
            check(ok, f"{name}: ground {g:.3f}, ray {g + up:.2f} -> {g - down:.2f}: patched "
                      f"{'HIT %.4f' % hp if hp is not None else 'MISS'}, factory {'HIT %.4f' % hf if hf is not None else 'MISS'}"
                      + (" (identical)" if shipped and hp == hf else ""))
    rnd = random.Random(11)
    same = tested = 0
    while tested < 400:
        x, z = rnd.uniform(-1190, 1190), rnd.uniform(-1190, 1190)
        g = land_tri(H, x, z)
        if g > 79.0:
            continue
        tested += 1
        hp = P.cast((x, g + 1.0, z), (x, g - 1.0, z))
        hf = F.cast((x, g + 1.0, z), (x, g - 1.0, z))
        same += hp == hf
    check(same == tested, f"{same} / {tested} random spots under 80 m: patched hit == factory hit, bit for bit")

    print("C  GetExactAltitude 0x0042b9c0 (MessageBoxA and the wrapper 0x004557e0 counted)")
    hills = {}
    for E in (P, F):
        E.set_land(alt_re)
    cx, cz = 287.0, -150.0                              # open ground (the cliff report's control spot)
    c0, r0 = int((cx + 1200) / 4), int((1200 - cz) / 4)

    def hill(E, h):
        m = bytearray(alt_re)
        for r in range(r0 - 3, r0 + 4):
            for c in range(c0 - 3, c0 + 4):
                struct.pack_into("<f", m, (r * 600 + c) * 4, h)
        E.mu.mem_write(THIS + 0x215C, bytes(m))
        return struct.unpack("<360000f", bytes(m))

    for E, lab in ((P, "patched"), (F, "factory")):
        E.msgbox = E.wrapper = 0
        E.mu.mem_write(THIS + 0x215C, alt_re)
        v89 = E.exact(876.0, 836.0)
        res = {"89": v89}
        for h in (300.0, 500.0):
            hm = hill(E, h)
            m0, w0 = E.msgbox, E.wrapper
            v = E.exact(cx + 1.3, cz - 0.7)
            res[h] = (v, E.wrapper - w0, bilinear(hm, cx + 1.3, cz - 0.7))
        # a miss at a different place in the cell (u, v not 0): the blend must follow the land
        hm = hill(E, 500.0)
        m = bytearray(alt_re)
        for r in range(r0 - 3, r0 + 4):
            for c in range(c0 - 3, c0 + 4):
                struct.pack_into("<f", m, (r * 600 + c) * 4, 500.0 + 3.0 * (c - c0) - 2.0 * (r - r0))
        E.mu.mem_write(THIS + 0x215C, bytes(m))
        hm2 = struct.unpack("<360000f", bytes(m))
        vs = E.exact(cx + 2.7, cz - 1.9)
        res["slope"] = (vs, bilinear(hm2, cx + 2.7, cz - 1.9))
        E.mu.mem_write(THIS + 0x215C, alt_re)
        hills[lab] = res
        print(f"     {lab}: 89 m -> {v89:.4f}; 300 m hill -> {res[300.0][0]:.4f}; 500 m hill -> {res[500.0][0]:.4f}; "
              f"sloped 500 m hill -> {vs:.4f} (bilinear {res['slope'][1]:.4f}); MessageBox wrapper reached "
              f"{E.wrapper}x, MessageBoxA {E.msgbox}x")
    p, f = hills["patched"], hills["factory"]
    check(abs(p["89"] - land_tri(H, 876.0, 836.0)) < 1e-3, f"patched: Cliff A top 89 m -> {p['89']:.4f} (ground {land_tri(H, 876.0, 836.0):.4f})")
    check(abs(p[300.0][0] - 300.0) < 1e-3 and p[300.0][1] == 0, "patched: a 300 m hill -> 300 (the ray from 480 m hits), no MessageBox")
    check(abs(p[500.0][0] - 500.0) < 1e-3 and p[500.0][1] == 0,
          "patched: a 500 m hill (above the 480 m ray: a MISS) -> 500 from the land, no MessageBox")
    check(abs(p["slope"][0] - p["slope"][1]) < 1e-3, f"patched: a miss on a sloped cell -> the bilinear land height "
                                                    f"({p['slope'][0]:.4f} vs {p['slope'][1]:.4f})")
    check(P.msgbox == 0 and P.wrapper == 0, "patched: the MessageBox code was NEVER reached")
    check(f[300.0][1] == 1 and f[300.0][0] == 0.0 and f[500.0][1] == 1 and F.wrapper >= 2,
          f"factory (control): the 300 / 500 m hills reach the MessageBox ({F.wrapper}x) and return 0")
    for lab, hm_file, hm in (("player's", alt_re, H), ("factory", alt_fac, HF)):
        for E in (P, F):
            E.set_land(hm_file)
            E.msgbox = E.wrapper = 0
        rnd = random.Random(5)
        worst = 0.0
        for _ in range(2000):
            x, z = rnd.uniform(-1199, 1199), rnd.uniform(-1199, 1199)
            a, b = P.exact(x, z), F.exact(x, z)
            worst = max(worst, abs(a - b))
        check(worst < 1e-3 and P.wrapper == 0 and P.msgbox == 0 and F.wrapper == 0,
              f"{lab} map, 2000 random spots: patched = factory within {worst:.2e} m, MessageBox never reached")

    print("D  what the dry build changes for tallland")
    fx = racemod.sections(fexe)[0]
    text_lo, text_hi = fx[0], fx[0] + fx[1]
    sites = [(a, 4) for a in racemod.TL_SITES] + [(0x0042BD02, 7)] + [(a, len(bytes.fromhex(o)))
                                                                       for a, o, _, _ in racemod.TL_BOX_SITES]
    diff = [a for a in range(text_lo, text_hi) if racemod.read_at(pexe, a, 1) != racemod.read_at(fexe, a, 1)]
    mine = {a + i for a, n in sites for i in range(n)}
    in_sites = [a for a in diff if a in mine]
    print(f"     .text differs at {len(diff)} bytes, {len(in_sites)} of them at tallland's sites")
    if path is None:
        check(set(diff) <= mine, "the in-memory tallland build changes .text only at its 4 disp32, the miss hook and the "
                                 "3 view-box loads")
    else:
        other = [a for a in diff if a not in mine]
        check(set(in_sites) == {a for a in mine if racemod.read_at(pexe, a, 1) != racemod.read_at(fexe, a, 1)},
              f"all tallland sites carry the patch ({len(other)} other .text bytes belong to the other extras)")
    kp = struct.unpack("<I", racemod.read_at(pexe, 0x0043091E, 4))[0]
    kv = struct.unpack("<f", racemod.read_at(pexe, kp, 4))[0]
    check(kp != racemod.TL_FACTORY_K and kv == 6.0 and all(
        racemod.read_at(pexe, a, 4) == struct.pack("<I", kp) for a in racemod.TL_SITES),
        f"editor detection: u32 at 0x0043091E = {kp:#x} (not 0x568594), float there = {kv:g}, all 4 sites point at it")

    print("E  land part view-test corners (the real 0x00428f30 on fake parts)")
    lo, hi = racemod.TL_BOX_BOTTOM, racemod.TL_BOX_BOTTOM + racemod.TL_BOX_HEIGHT
    worst_ok = True
    for xx, zz in ((0, 0), (7, 12), (19, 19), (11, 3)):
        got = {}
        for E, lab in ((P, "patched"), (F, "factory")):
            E.set_land(alt_re)
            E.mu.mem_write(THIS + 0x108, struct.pack("<I", 30))           # samples per part side (120 m / 4 m)
            part = HEAP + 0x300000
            E.mu.mem_write(part, bytes(0x5400))
            E.mu.mem_write(part, struct.pack("<II", xx, zz))
            E.call(0x00428F30, part, [])
            got[lab] = {"corners": E.f32(part + 0x5350, 24), "rest": bytes(E.mu.mem_read(part + 0x5338, 0x18))
                        + bytes(E.mu.mem_read(part + 0x53B0, 0x1C))}
        pc, fc = got["patched"]["corners"], got["factory"]["corners"]
        xz_same = all(pc[3 * k] == fc[3 * k] and pc[3 * k + 2] == fc[3 * k + 2] for k in range(8))
        fy = sorted(round(fc[3 * k + 1], 4) for k in range(8))
        py_ = sorted(round(pc[3 * k + 1], 4) for k in range(8))
        rest_same = got["patched"]["rest"] == got["factory"]["rest"]
        ok = xz_same and fy == [0.0] * 4 + [80.0] * 4 and py_ == [lo] * 4 + [hi] * 4 and rest_same
        worst_ok &= ok
        print(f"     part {xx:02}_{zz:02}: corner x/z same {xz_same}; y factory {fy[0]:g}/{fy[-1]:g}, patched "
              f"{py_[0]:g}/{py_[-1]:g}; min max size centre radius identical {rest_same}")
        # the corners still span the part's own square
        xs = sorted({pc[3 * k] for k in range(8)})
        zs = sorted({pc[3 * k + 2] for k in range(8)})
        worst_ok &= len(xs) == 2 and len(zs) == 2 and abs(xs[1] - xs[0] - 120.0) < 1e-3 and abs(zs[1] - zs[0] - 120.0) < 1e-3
    check(worst_ok, f"4 parts: the corners go {lo:g} .. {hi:g} m (factory 0 .. 80), x / z and every other box field unchanged")

    print(f"\n{'ALL GOOD' if not FAILS else str(len(FAILS)) + ' FAILED'}")
    print(f"{sum(RAN)}/{len(RAN)} checks passed")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
