r"""objupcheck.py - proof for racemod's `objup` extra (2026-11-12), in Unicorn, with the game's OWN loader.

    objupcheck.py [patched game.exe | the World Editor's dry-built game.exe (viewerpatch.py VIEWER_OUT)]

The patched image is a racemod DRY build (or, without an argument, the pristine baseline racemod.BACKUP + modsect, hlsect,
objup built in memory). The factory image is racemod.BACKUP. Nothing is written anywhere; the paks are only read.

What runs for real: the StaticObjects.obj loader 0x00429470 from its first instruction to its close call 0x00429789
(sprintf, srand, strstr, atof 0x0054b6a9 with its locale code, and the pak line reader 0x0046eca0 itself - the fixed-width
reads included). What is stood in for:
    0x0046fb50  open       hands out pak handle 0x3e8 whose buffer is the file, decoded (XOR 0x80) like the real open;
                           the name the exe asks for is checked
    0x00552b11  _getptd    returns a per-thread block whose locale pointers are the image's own globals
                           (0x005b1aa8 / 0x005b18c8), so atof / sprintf / srand run their real code without the FS segment
    0x00453d10  add        records ecx, every register, esp, the 5 arguments and the name / pos / look / up they point at,
                           returns a fake object (the loader stores it and writes +0x9d4, as in the game)

  A  synthetic blocks: 'Object up direction:' lines (the editor's fixed-width layout) give that up to add; the same file
     without the line, with a short / unlabelled / garbage / zero / huge line gives (0, 1, 0); the factory exe gives
     (0, 1, 0) for every one of them, and everything else it passes to add is identical to the file without the line
     (unpatched games ignore the line).
  B  every StaticObjects.obj in the FACTORY Objects.pak and in the RE install's Objects.pak (read-only): patched and
     factory exe make the same add calls (count, every register, esp, arguments, every float bit for bit).
  C  the cave: the exe differs from the factory only at 0x004296E2 (11 bytes) in .text; the editor detection byte is 0xE9."""
import os
import struct
import sys

from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_EDX,
                               UC_X86_REG_ESI, UC_X86_REG_EDI, UC_X86_REG_EBP, UC_X86_REG_EIP, UC_X86_REG_XMM0,
                               UC_X86_REG_XMM1)

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import crpak
import racemod

RE_DATA = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"
FACTORY_DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
IMG, STOP = 0x00400000, 0x00001000
STACK, HEAP = 0x10000000, 0x20000000
LOADER, LOADER_END = 0x00429470, 0x00429789
OPEN, GETPTD, ADD = 0x0046FB50, 0x00552B11, 0x00453D10
VFS = 0x012CC128
FAILS = []


def check(ok, what):
    print(("  PASS  " if ok else "  FAIL  ") + what, flush=True)
    if not ok:
        FAILS.append(what)


def patched_image(path):
    if path:
        return open(path, "rb").read()
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "objup"):
        for va, orig, new, _ in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


class Loader:
    def __init__(self, exe):
        mu = self.mu = Uc(UC_ARCH_X86, UC_MODE_32)
        secs = racemod.sections(exe)
        end = max(b + max(v, rs) for b, v, _, rs in secs)
        mu.mem_map(IMG, (end - IMG + 0xFFFF) & ~0xFFFF)
        mu.mem_write(IMG, exe[:0x1000])
        for b, v, r, rs in secs:
            mu.mem_write(b, exe[r:r + rs])
        self.image = bytes(mu.mem_read(IMG, (end - IMG + 0xFFFF) & ~0xFFFF))
        mu.mem_map(0, 0x10000)
        mu.mem_map(STACK, 0x100000)
        mu.mem_map(HEAP, 0x1000000)
        self.this, self.table, self.ptd, self.data = HEAP, HEAP + 0x10000, HEAP + 0x11000, HEAP + 0x100000
        self.objs = HEAP + 0x800000
        mu.hook_add(UC_HOOK_CODE, self._open, begin=OPEN, end=OPEN)
        mu.hook_add(UC_HOOK_CODE, self._getptd, begin=GETPTD, end=GETPTD)
        mu.hook_add(UC_HOOK_CODE, self._add, begin=ADD, end=ADD)

    def _ret(self, value, argbytes):
        mu = self.mu
        esp = mu.reg_read(UC_X86_REG_ESP)
        back = struct.unpack("<I", mu.mem_read(esp, 4))[0]
        mu.reg_write(UC_X86_REG_EAX, value & 0xFFFFFFFF)
        mu.reg_write(UC_X86_REG_ESP, esp + 4 + argbytes)
        mu.reg_write(UC_X86_REG_EIP, back)

    def _arg(self, k):
        return struct.unpack("<I", self.mu.mem_read(self.mu.reg_read(UC_X86_REG_ESP) + 4 + 4 * k, 4))[0]

    def _str(self, a, n=256):
        return bytes(self.mu.mem_read(a, n)).split(b"\0")[0]

    def _open(self, mu, a, s, u):
        self.opened = (self._str(self._arg(0)), self._arg(1))
        self._ret(0x3E8, 0xC)

    def _getptd(self, mu, a, s, u):
        self.getptd += 1
        self._ret(self.ptd, 0)

    def _add(self, mu, a, s, u):
        r = {k: mu.reg_read(v) for k, v in (("eax", UC_X86_REG_EAX), ("ebx", UC_X86_REG_EBX), ("ecx", UC_X86_REG_ECX),
                                             ("edx", UC_X86_REG_EDX), ("esi", UC_X86_REG_ESI), ("edi", UC_X86_REG_EDI),
                                             ("ebp", UC_X86_REG_EBP), ("esp", UC_X86_REG_ESP))}
        r["xmm0"] = mu.reg_read(UC_X86_REG_XMM0) & 0xFFFFFFFF
        r["xmm1"] = mu.reg_read(UC_X86_REG_XMM1) & 0xFFFFFFFF
        args = [self._arg(k) for k in range(5)]
        r["args"] = tuple(args)
        r["name"] = self._str(args[0])
        r["pos"], r["look"], r["up"] = (bytes(mu.mem_read(p, 12)) for p in args[1:4])
        self.calls.append(r)
        self._ret(self.objs + 0x1000 * len(self.calls), 0x14)

    def run(self, folder, text):
        """the real loader on one StaticObjects.obj (text = the DECODED file)"""
        mu = self.mu
        self.calls, self.opened, self.getptd = [], None, 0
        mu.mem_write(self.this, bytes(0x6000))
        mu.mem_write(self.ptd, bytes(0x400))
        mu.mem_write(self.ptd + 0x68, self.image[0x005B18C8 - IMG:0x005B18C8 - IMG + 4])      # ptmbcinfo
        mu.mem_write(self.ptd + 0x6C, self.image[0x005B1AA8 - IMG:0x005B1AA8 - IMG + 4])      # ptlocinfo
        mu.mem_write(self.data, text + bytes(0x400))
        mu.mem_write(self.table, bytes(0x110))
        mu.mem_write(self.table + 0x108, struct.pack("<II", self.data, 0))
        mu.mem_write(VFS + 0x10, struct.pack("<I", self.table))
        name = HEAP + 0x12000
        mu.mem_write(name, folder.encode() + b"\0")
        sp = STACK + 0xF0000
        mu.mem_write(sp, struct.pack("<II", STOP, name))
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, self.this)
        for reg in (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_EDX, UC_X86_REG_ESI, UC_X86_REG_EDI, UC_X86_REG_EBP):
            mu.reg_write(reg, 0)
        mu.emu_start(LOADER, LOADER_END, count=200_000_000)
        assert mu.reg_read(UC_X86_REG_EIP) == LOADER_END
        count = struct.unpack("<I", mu.mem_read(self.this + 0x5324, 4))[0]
        assert count == len(self.calls), (count, len(self.calls))
        return self.calls


def ups(calls):
    return [struct.unpack("<3f", c["up"]) for c in calls]


def same_but_up(a, b):
    return [{k: v for k, v in c.items() if k != "up"} for c in a] == [{k: v for k, v in c.items() if k != "up"} for c in b]


HDR = ("/" * 59 + "\r\n" + "//  Static objects list" + " " * 34 + "//\r\n" + "/" * 59 + "\r\n")


def block(name, pos, look, fourth=""):
    lab = lambda s: s.ljust(32)
    return (lab("Object file name:") + name + "\r\n" + lab("Object position:") + pos + "\r\n"
            + lab("Object orientation:") + look + "\r\n" + fourth + "\r\n")


def objfile(blocks):
    return (HDR + "".join(blocks) + "/" * 59 + "\r\n").encode("latin-1")


UP_LAB = "Object up direction:".ljust(32)
CASES = [
    # (label, 4th line, expected up from the PATCHED exe)
    ("rolled 15 degrees", UP_LAB + "0.258819,0.965926,0.000000", (0.258819, 0.965926, 0.0)),
    ("rolled -30 degrees, pitched", UP_LAB + "-0.50000,0.836516,0.224144", (-0.5, 0.836516, 0.224144)),
    ("upside down", UP_LAB + "0.000000,-1.00000,0.000000", (0.0, -1.0, 0.0)),
    ("not unit (kept as written)", UP_LAB + "0.000000,2.000000,0.000000", (0.0, 2.0, 0.0)),
    ("space separated, fixed width", UP_LAB + "0.707107 0.707107 0.000000", (0.707107, 0.707107, 0.0)),
    ("no line (factory blank)", "", (0.0, 1.0, 0.0)),
    ("label only, too short", UP_LAB + "0.5,0.5,0", (0.0, 1.0, 0.0)),
    ("label without the colon", "Object up direction".ljust(32) + "0.258819,0.965926,0.000000", (0.0, 1.0, 0.0)),
    ("wrong label", "Object position:".ljust(32) + "0.258819,0.965926,0.000000", (0.0, 1.0, 0.0)),
    ("garbage numbers", UP_LAB + "abcdefgh,ijklmnop,qrstuv", (0.0, 1.0, 0.0)),
    ("zero vector", UP_LAB + "0.000000,0.000000,0.000000", (0.0, 1.0, 0.0)),
    ("tiny vector (|up|^2 < 0.01)", UP_LAB + "0.050000,0.050000,0.050000", (0.0, 1.0, 0.0)),
    ("huge vector (|up|^2 > 1e6)", UP_LAB + "99999.00,99999.00,99999.00", (0.0, 1.0, 0.0)),
    ("infinite", UP_LAB + "1e999999,0.000000,0.000000", (0.0, 1.0, 0.0)),
]


def f32(v):
    return struct.unpack("<f", struct.pack("<f", v))[0]


def part_a(P, F):
    pos, look = "-1011.20,17.47723,1039.368", "-1034.04,17.47723,1136.724"
    plain = objfile([block("Data/Static/Buildings/LHouses/01/Main02.obj", pos, look)])
    rp, rf = P.run("Data/Landscape/01_01", plain), F.run("Data/Landscape/01_01", plain)
    check(P.opened == (b"Data/Landscape/01_01/StaticObjects.obj", 0x3E8) and len(rp) == 1 and P.getptd > 0,
          f"the loader asks for {P.opened[0].decode()} in archive {P.opened[1]:#x}; one add; atof's locale code ran "
          f"({P.getptd} _getptd calls)")
    check(rp == rf, "a file without the up line: patched add call == factory add call (registers, esp, args, floats)")
    print(f"     add(name {rp[0]['name'].decode()}, pos {struct.unpack('<3f', rp[0]['pos'])}, "
          f"look {struct.unpack('<3f', rp[0]['look'])}, up {struct.unpack('<3f', rp[0]['up'])}, {rp[0]['args'][4]:#x})")
    for lab, line, want in CASES:
        txt = objfile([block("Data/Static/Buildings/LHouses/01/Main02.obj", pos, look, line),
                       block("Data/Static/Decor/Lamp01.obj", "-1030.50,17.44915,1013.856", "-956.274,17.44915,946.84")])
        cp, cf = P.run("Data/Landscape/01_01", txt), F.run("Data/Landscape/01_01", txt)
        up_p, up_f = ups(cp), ups(cf)
        ok = (len(cp) == len(cf) == 2 and all(abs(a - f32(b)) == 0 for a, b in zip(up_p[0], want))
              and up_p[1] == (0.0, 1.0, 0.0) and up_f == [(0.0, 1.0, 0.0)] * 2 and same_but_up(cp, cf)
              and cp[0]["name"] == rp[0]["name"] and cp[0]["pos"] == rp[0]["pos"] and cp[0]["look"] == rp[0]["look"])
        check(ok, f"{lab:31s}: patched up {tuple(round(v, 6) for v in up_p[0])}, next object {up_p[1]}; factory "
                  f"{up_f[0]}; everything else identical")
    # unpatched games ignore the line: the factory exe on the file WITH the line == on the file without it
    many = objfile([block(f"Data/Static/Decor/Lamp0{k % 9 + 1}.obj", f"{-1000 + k:8.2f},17.44915,{1000 + k:.3f}",
                          "-956.274,17.44915,946.84", CASES[k % len(CASES)][1]) for k in range(40)])
    none = objfile([block(f"Data/Static/Decor/Lamp0{k % 9 + 1}.obj", f"{-1000 + k:8.2f},17.44915,{1000 + k:.3f}",
                          "-956.274,17.44915,946.84") for k in range(40)])
    a, b = F.run("Data/Landscape/02_02", many), F.run("Data/Landscape/02_02", none)
    check(len(a) == 40 and a == b, "factory exe: 40 blocks with assorted up lines == the same 40 blocks without them "
                                   "(an unpatched game ignores the line completely)")
    c = P.run("Data/Landscape/02_02", many)
    check(len(c) == 40 and same_but_up(a, c) and ups(c) == [tuple(f32(v) for v in CASES[k % len(CASES)][2])
                                                             for k in range(40)],
          "patched exe: the same 40 blocks, every up as expected, everything else identical")


def files(data_dir):
    e, _, p, _ = crpak.load_archive(data_dir, "Objects")
    out = []
    for (n, _, _), pl in zip(e, p):
        if n.endswith("/StaticObjects.obj") and n.startswith("Data/Landscape/"):
            out.append((n[:-len("/StaticObjects.obj")], bytes(b ^ 0x80 for b in pl)))
    return out


def part_b(P, F):
    for lab, d in (("FACTORY", FACTORY_DATA), ("RE install (player's)", RE_DATA)):
        fl = files(d)
        n_obj = bad = with_line = 0
        first = None
        for folder, text in fl:
            if b"Object up direction:" in text:
                with_line += 1
            cp, cf = P.run(folder, text), F.run(folder, text)
            n_obj += len(cf)
            if cp != cf:
                bad += 1
                first = first or folder
        check(bad == 0 and n_obj > 0, f"{lab} Objects.pak: {len(fl)} StaticObjects.obj, {n_obj} objects: patched add "
                                      f"calls == factory add calls in every file"
                                      + (f" ({with_line} files carry up lines)" if with_line else "")
                                      + (f"  first different: {first}" if first else ""))


def part_c(pexe, fexe, path):
    text = racemod.sections(fexe)[0]
    lo, hi = text[0], text[0] + text[1]
    diff = [a for a in range(0x00429470, 0x004297D0) if racemod.read_at(pexe, a, 1) != racemod.read_at(fexe, a, 1)]
    check(set(diff) <= set(range(0x004296E2, 0x004296E2 + 11)) and diff and diff[0] == 0x004296E2,
          f"the loader differs from the factory only at 0x004296E2.. ({len(diff)} bytes: the 5-byte jmp + 6 nops)")
    if path is None:
        alld = [a for a in range(lo, hi) if racemod.read_at(pexe, a, 1) != racemod.read_at(fexe, a, 1)]
        check(set(alld) <= set(range(0x004296E2, 0x004296E2 + 11)), f"the in-memory objup build changes .text only there")
    check(racemod.read_at(pexe, 0x004296E2, 1) == b"\xE9" and racemod.read_at(fexe, 0x004296E2, 1) == b"\x0F",
          "editor detection: byte at 0x004296E2 = 0xE9 patched, 0x0F factory")


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    path = args[0] if args else None
    pexe = patched_image(path)
    fexe = open(racemod.BACKUP, "rb").read()
    print(f"patched image: {path or 'built in memory (modsect, hlsect, objup)'}")
    P, F = Loader(pexe), Loader(fexe)
    print("A  synthetic blocks through the real loader 0x00429470")
    part_a(P, F)
    print("B  every StaticObjects.obj, patched vs factory")
    part_b(P, F)
    print("C  bytes")
    part_c(pexe, fexe, path)
    print(f"\n{'ALL GOOD' if not FAILS else str(len(FAILS)) + ' FAILED'}")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
