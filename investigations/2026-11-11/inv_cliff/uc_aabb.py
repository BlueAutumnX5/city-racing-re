"""Unicorn proof: run the factory game.exe's own btHeightfieldTerrainShape ctor (0x525b10),
setLocalScaling (vtable +0x14 = 0x525d20) and getAabb (vtable +4 = 0x525d80) with EXACTLY the
arguments 0x430850 passes (600, 600, data, MaxAlt*2, upAxis 1, float 1, flip 1; scaling (4,1,4);
body origin (-2, 0, 2), identity basis) and print the world AABB the broadphase and rayTest see.
Also runs getHeightFieldValue (0x525cc0) on a sample to show heights are used RAW (not centred)."""
import struct, sys
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_cliff")
import x
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX

STOP = 0x00001000


def make():
    mu = Uc(UC_ARCH_X86, UC_MODE_32)
    mu.mem_map(0x400000, 0x2400000)
    for b, v, r, rs in x.secs:
        mu.mem_write(b, x.exe[r:r + min(rs, v)])
    mu.mem_map(0, 0x10000)          # STOP page
    mu.mem_map(0x10000000, 0x200000)  # stack + heap
    return mu


def call(mu, fn, ecx, args):
    sp = 0x10100000
    data = struct.pack("<I", STOP) + b"".join(struct.pack("<I", a) if isinstance(a, int) else struct.pack("<f", a) for a in args)
    sp -= len(data)
    mu.mem_write(sp, data)
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.reg_write(UC_X86_REG_ECX, ecx)
    mu.emu_start(fn, STOP)


def fl(mu, a, n):
    return struct.unpack("<%df" % n, mu.mem_read(a, 4 * n))


def run(max_alt_k, label):
    mu = make()
    shape = 0x10180000
    heights = 0x10190000
    # 3x3 corner of fake data: put 89.232 at (x=0, y=0) to read it back raw
    mu.mem_write(heights, struct.pack("<f", 89.232))
    max_alt = 80.0  # LandscapeData.obj "Max altitude (m): 80.0" (Editor, RE and factory: same sha 2698c4d77807833d)
    maxh = max_alt * max_alt_k
    call(mu, 0x525b10, shape, [600, 600, heights, maxh, 1, 1, 1])
    # 0x430944..0x430992: setLocalScaling((4, 1, 4, 0)) through vtable +0x14
    vt = struct.unpack("<I", mu.mem_read(shape, 4))[0]
    setls = struct.unpack("<I", mu.mem_read(vt + 0x14, 4))[0]
    getaabb = struct.unpack("<I", mu.mem_read(vt + 0x4, 4))[0]
    gethv = struct.unpack("<I", mu.mem_read(vt + 0x30, 4))[0]
    vec = 0x10170000
    mu.mem_write(vec, struct.pack("<4f", 4.0, 1.0, 4.0, 0.0))
    call(mu, setls, shape, [vec])
    # transform: basis rows identity, origin (4*-0.5, 0, 4*0.5) = (-2, 0, 2)
    tr = 0x10171000
    mu.mem_write(tr, struct.pack("<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -2.0, 0.0, 2.0, 0))
    amin, amax = 0x10172000, 0x10172100
    call(mu, getaabb, shape, [tr, amin, amax])
    call(mu, gethv, shape, [0, 0])
    print(f"{label}: vtable {vt:#x} setLocalScaling {setls:#x} getAabb {getaabb:#x} getHeightFieldValue {gethv:#x}")
    print(f"  maxHeight arg {maxh:g}; shape +0x10 localAabbMin {fl(mu, shape + 0x10, 3)} +0x20 localAabbMax {fl(mu, shape + 0x20, 3)}")
    print(f"  margin {fl(mu, shape + 0xc, 1)[0]}  scaling {fl(mu, shape + 0x50, 3)}")
    print(f"  WORLD AABB min {tuple(round(v, 3) for v in fl(mu, amin, 3))} max {tuple(round(v, 3) for v in fl(mu, amax, 3))}")


run(2.0, "FACTORY (mulss [0x568594] = 2.0)")
run(5.0, "PATCHED (x5.0, proposed)")
