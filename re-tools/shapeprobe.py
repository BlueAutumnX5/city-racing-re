r"""shapeprobe.py - READ-ONLY: what collision SHAPES the Bullet world holds round the camera (2026-11-22, audio design
step 2: can sound rays use the game's real walls - the tunnel built from buildings - instead of the echo system's
4-side boxes?).

Per collision object (world [0x02610028], count +8, array +0x10; object: transform +4, origin +0x34, shape +0xa8,
flags +0xac bit 0 = static): the shape's VTABLE. Each vtable is named statically from game.exe: Bullet shapes have a
virtual getName() that is `mov eax, offset "Name"; ret` - the first vtable slot of that form whose string is a short
printable name. Prints, per vtable: name, how many objects (static / moving) within the radius, and a sample's raw
dwords so the layout can be read. Compound shapes: the child shapes' vtables too.

    shapeprobe.py [radius m, default 60]"""
import collections
import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402
import racemod  # noqa: E402

WORLD, CAMERA, CAM_EYE = 0x02610028, 0x02610010, 0x70
ex = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(ex)


def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v:
            return ex[r + va - b: r + va - b + n]
    return b""


def cstr(va):
    s = rd(va, 64).split(b"\0")[0]
    return s.decode("latin-1") if s and all(32 <= c < 127 for c in s) and len(s) >= 3 else None


_names = {}


def vt_name(vt):
    """the getName() string of a vtable in game.exe (slots 0..40: `b8 imm32 c3` = mov eax, imm; ret)"""
    if vt in _names:
        return _names[vt]
    name = None
    for k in range(40):
        f = rd(vt + 4 * k, 4)
        if len(f) < 4:
            break
        fn = struct.unpack("<I", f)[0]
        code = rd(fn, 6)
        if len(code) == 6 and code[0] == 0xB8 and code[5] == 0xC3:
            s = cstr(struct.unpack("<I", code[1:5])[0])
            if s and s.replace(" ", "").isalnum():
                name = f"{s} (slot {k})"
                break
    _names[vt] = name or "?"
    return _names[vt]


def main():
    radius = float(sys.argv[1]) if len(sys.argv) > 1 else 60.0
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    l = f3(p.u32(CAMERA) + CAM_EYE)
    world = p.u32(WORLD)
    n, arr = p.u32(world + 8), p.u32(world + 0x10)
    objs = struct.unpack(f"<{n}I", p.read(arr, 4 * n))
    print(f"camera ({l[0]:.1f}, {l[1]:.1f}, {l[2]:.1f}); {n} collision objects in the world")
    by_vt = collections.defaultdict(lambda: [0, 0, None, 1e9])
    for o in objs:
        try:
            org = f3(o + 0x34)
            d = math.dist((org[0], org[2]), (l[0], l[2]))
            if d > radius:
                continue
            sh = p.u32(o + 0xa8)
            vt = p.u32(sh)
            st = p.u32(o + 0xac) & 1
            e = by_vt[vt]
            e[0 if st else 1] += 1
            if d < e[3]:
                e[2], e[3] = (o, sh), d
        except OSError:
            continue
    for vt, (ns, nm, sample, d) in sorted(by_vt.items(), key=lambda kv: -(kv[1][0] + kv[1][1])):
        print(f"\nvtable {vt:#x} = {vt_name(vt)}: {ns} static, {nm} moving; nearest {d:.1f} m")
        o, sh = sample
        raw = struct.unpack("<24I", p.read(sh, 96))
        print("   shape dwords +0x00..: " + " ".join(f"{x:08x}" for x in raw[:12]))
        print("                 +0x30..: " + " ".join(f"{x:08x}" for x in raw[12:]))
        fl = struct.unpack("<24f", p.read(sh, 96))
        print("   as floats (+0x10..+0x3c): " + " ".join(f"{x:.3g}" for x in fl[4:16]))
        print(f"   object {o:#x} origin " + " ".join(f"{x:.1f}" for x in f3(o + 0x34)))


if __name__ == "__main__":
    main()
