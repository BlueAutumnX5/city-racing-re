"""Unicorn: the exe's statically linked D3DXIntersectTri (0x489578, stdcall, 8 args) as GetExactAltitude
(0x42b9c0) uses it: ray from y = MaxAlt*2 = 160 straight down. Triangle below 160 -> hit; above -> ?"""
import struct, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_EAX
STOP = 0x1000
mu = Uc(UC_ARCH_X86, UC_MODE_32)
mu.mem_map(0x400000, 0x2400000)
for b, v, r, rs in x.secs:
    mu.mem_write(b, x.exe[r:r + min(rs, v)])
mu.mem_map(0, 0x10000)
mu.mem_map(0x10000000, 0x100000)
B = 0x10080000


def test(h, origin=160.0):
    p = [(0, h, 0), (4, h, 0), (0, h, -4)]
    addrs = []
    for i, v in enumerate(p + [(1, origin, -1), (0, -1, 0)]):
        a = B + i * 16
        mu.mem_write(a, struct.pack("<3f", *v))
        addrs.append(a)
    u, vv, d = B + 0x100, B + 0x110, B + 0x120
    mu.mem_write(d, struct.pack("<f", -999))
    sp = 0x10070000
    args = addrs + [u, vv, d]
    mu.mem_write(sp, struct.pack("<9I", STOP, *args))
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.emu_start(0x489578, STOP)
    hit = mu.reg_read(UC_X86_REG_EAX)
    dist = struct.unpack("<f", mu.mem_read(d, 4))[0]
    print(f"triangle at y {h:6.1f}, ray from {origin}: hit={hit} dist={dist:.3f} -> height {origin - dist if hit else 0.0:.3f}")


for h in (89.232, 159.9, 160.1, 200.0):
    test(h)
