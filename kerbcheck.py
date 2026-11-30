r"""kerbcheck.py - racemod `kerbs` (2026-11-14, parked #11: the 2008 original's kerbs lift the wheels, the 2011
GameTop build's do not; investigations\2026-11-14-kerbs). Runs the game's REAL Bullet code in Unicorn on REAL
MeshShape.dat parts of the shipped map:

1. the cause: the file's saved tree (btOptimizedBvh, 2008 layout) walked from +0xA8 (2008's reader) answers vertical
   wheel rays exactly like a brute-force test of every triangle; walked from +0xB0 (the 2011 reader) it does not
2. the fix: the game's btTriangleIndexVertexArray ctor (0x00519ba0) on the file's triangles, then the patched path
   (0x0042e60f -> KB_CAVE -> btBvhTriangleMeshShape(mesh, quantized 1, BUILD 1)) up to 0x0042e61e: a tree owned at
   +0x34 / +0x39, quantized; walked, it answers 400 wheel rays exactly as brute force (hits AND misses)
3. the two stale-tree stores at 0x0042e62a are gone (nops), the site jumps to the cave, the stock bytes are what
   the patch expects
The game's allocators (0x0054a5e0 aligned, 0x0054a90c new) and frees are served by a bump heap here.
"""
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import crpak
import racemod
import racesim
from unicorn import UC_HOOK_CODE, UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_ESI, UC_X86_REG_ESP,
                               UC_X86_REG_EIP)

STOCK_DATA = r"C:\Program Files (x86)\GameTop.com\City Racing\Data"
PARTS = ("13_15", "12_15", "12_14", "08_03")   # the three biggest city parts + the smallest
HEAP, HEAP_N = 0x30000000, 0x02000000
STK, RET, TEB = 0x2F000000, 0x2D000000, 0x2C000000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def mesh_file(part):
    e, _, p, _ = crpak.load_archive(STOCK_DATA, "World")
    return dict(zip([n for n, _, _ in e], p))[f"Data/Landscape/{part}/MeshShape.dat"]


def parse(b):
    size = struct.unpack_from("<I", b, 0)[0]
    blob = b[4:4 + size]
    o = 4 + size
    nv, ni = struct.unpack_from("<II", b, o)
    o += 8
    verts = [struct.unpack_from("<3f", b, o + 16 * k) for k in range(nv)]
    o += 16 * nv
    idx = list(struct.unpack_from(f"<{ni}I", b, o))
    return blob, verts, idx


def tri_hit(v0, v1, v2, x, z):
    """the height where the vertical line (x, z) meets the triangle (XZ barycentric), or None"""
    d = (v1[2] - v2[2]) * (v0[0] - v2[0]) + (v2[0] - v1[0]) * (v0[2] - v2[2])
    if abs(d) < 1e-12:
        return None
    a = ((v1[2] - v2[2]) * (x - v2[0]) + (v2[0] - v1[0]) * (z - v2[2])) / d
    c = ((v2[2] - v0[2]) * (x - v2[0]) + (v0[0] - v2[0]) * (z - v2[2])) / d
    w = 1 - a - c
    e = -1e-6
    if a < e or c < e or w < e:
        return None
    return a * v0[1] + c * v1[1] + w * v2[1]


def brute(verts, idx, x, z):
    return sorted(round(h, 4) for t in range(len(idx) // 3)
                  if (h := tri_hit(verts[idx[3 * t]], verts[idx[3 * t + 1]], verts[idx[3 * t + 2]], x, z)) is not None)


def walk(nodes, qmin, quant, verts, idx, x, z):
    """Bullet's stackless quantized walk for the vertical line (x, z): the heights of the triangles it reaches"""
    qx = (x - qmin[0]) * quant[0]
    qz = (z - qmin[2]) * quant[2]
    out, i = [], 0
    while i < len(nodes):
        mn, mx, esc = nodes[i]
        over = mn[0] <= qx + 1 and qx - 1 <= mx[0] and mn[2] <= qz + 1 and qz - 1 <= mx[2]
        leaf = esc >= 0
        if leaf and over:
            t = esc & 0x1FFFFF
            if 3 * t + 2 < len(idx):
                h = tri_hit(verts[idx[3 * t]], verts[idx[3 * t + 1]], verts[idx[3 * t + 2]], x, z)
                if h is not None:
                    out.append(round(h, 4))
        if over or leaf:
            i += 1
        else:
            i += -esc if esc < 0 else 1
    return sorted(out)


def nodes_at(mem, at, n):
    out = []
    for k in range(n):
        q = struct.unpack_from("<6Hi", mem, at + 16 * k)
        out.append((q[0:3], q[3:6], q[6]))
    return out


class Emu:
    def __init__(self):
        self.mu = mu = racesim.Sim(racemod.ordered(["modsect", "hlsect", "kerbs"])).mu
        mu.mem_map(HEAP, HEAP_N, UC_PROT_ALL)
        mu.mem_map(STK - 0x100000, 0x200000, UC_PROT_ALL)
        mu.mem_map(RET, 0x1000, UC_PROT_ALL)
        # Bullet's ctors chain an SEH frame through fs:[0]: a thread block for FS (first frame = end of chain)
        # (32-bit mode: FS is a segment, so a 2-entry GDT whose entry 1 is a ring-0 data segment based at TEB)
        from unicorn.x86_const import UC_X86_REG_FS, UC_X86_REG_GDTR
        mu.mem_map(TEB, 0x2000, UC_PROT_ALL)
        mu.mem_write(TEB, struct.pack("<I", 0xFFFFFFFF))
        # racesim runs with no GDT (flat defaults); loading one re-reads the segments, so: a full flat set -
        # 1 code 32-bit, 2 data 32-bit (SS / DS / ES), 3 the thread block (FS)
        from unicorn.x86_const import UC_X86_REG_SS, UC_X86_REG_DS, UC_X86_REG_ES
        gdt = TEB + 0x1000

        def seg(base, lim, access, flags):
            return struct.pack("<HHBBBB", lim & 0xFFFF, base & 0xFFFF, (base >> 16) & 0xFF, access,
                               flags | ((lim >> 16) & 0xF), (base >> 24) & 0xFF)
        mu.mem_write(gdt, bytes(8) + seg(0, 0xFFFFF, 0x9A, 0xC0) + seg(0, 0xFFFFF, 0x92, 0xC0)
                     + seg(TEB, 0xFFF, 0x92, 0x40))
        mu.reg_write(UC_X86_REG_GDTR, (0, gdt, 4 * 8 - 1, 0x0))
        for r in (UC_X86_REG_SS, UC_X86_REG_DS, UC_X86_REG_ES):
            mu.reg_write(r, 2 << 3)
        mu.reg_write(UC_X86_REG_FS, 3 << 3)
        self.top = HEAP
        self.stop_at = set()
        mu.hook_add(UC_HOOK_CODE, self._code)

    def alloc(self, n, align=16):
        self.top = (self.top + align - 1) & ~(align - 1)
        a = self.top
        self.top += max(n, 1)
        assert self.top < HEAP + HEAP_N
        self.mu.mem_write(a, bytes(max(n, 1)))
        return a

    def _code(self, uc, addr, size, _):
        if addr in self.stop_at:
            uc.emu_stop()
            return
        r = lambda k: struct.unpack("<I", uc.mem_read(uc.reg_read(UC_X86_REG_ESP) + 4 * k, 4))[0]
        if addr in (0x0054A5E0, 0x0054A90C, 0x0054A5F0, 0x0054A91A, 0x0054A8E0):
            if addr == 0x0054A5E0:
                res = self.alloc(r(1), max(r(2), 4))
            elif addr == 0x0054A90C:
                res = self.alloc(r(1))
            else:
                res = 0                                   # free / delete: nothing to do in a bump heap
            ret = r(0)
            uc.reg_write(UC_X86_REG_EAX, res)
            uc.reg_write(UC_X86_REG_ESP, uc.reg_read(UC_X86_REG_ESP) + 4)
            uc.reg_write(UC_X86_REG_EIP, ret)

    def call(self, fn, ecx, args):
        mu = self.mu
        sp = STK - 0x400
        mu.mem_write(sp, struct.pack(f"<I{len(args)}I", RET, *args))
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, ecx)
        self.stop_at = {RET}
        mu.emu_start(fn, 0, count=50_000_000)
        return mu.reg_read(UC_X86_REG_EAX)

    def u32(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]


def main():
    print(f"kerbs: cave {racemod.KB_CAVE:#x}")
    emu = Emu()
    mu = emu.mu
    rnd = random.Random(1114)
    print("3. the patch sites")
    rel = struct.unpack("<i", mu.mem_read(0x0042E610, 4))[0]
    check("0x0042e60f jumps to the cave; 0x0042e62a's stale-tree stores are nops",
          mu.mem_read(0x0042E60F, 1) == b"\xe9" and 0x0042E614 + rel == racemod.KB_CAVE
          and bytes(mu.mem_read(0x0042E62A, 7)) == b"\x90" * 7)
    for part in PARTS:
        b = mesh_file(part)
        blob, verts, idx = parse(b)
        xs, zs = [v[0] for v in verts], [v[2] for v in verts]
        # sample spots: half on triangle centroids (must hit), half anywhere in the part (hits and misses)
        spots = []
        for _ in range(200):
            t = rnd.randrange(len(idx) // 3)
            v = [verts[idx[3 * t + k]] for k in range(3)]
            spots.append(((v[0][0] + v[1][0] + v[2][0]) / 3, (v[0][2] + v[1][2] + v[2][2]) / 3))
        for _ in range(200):
            spots.append((rnd.uniform(min(xs), max(xs)), rnd.uniform(min(zs), max(zs))))
        truth = [brute(verts, idx, x, z) for x, z in spots]
        hits = sum(1 for t in truth if t)
        print(f"part {part}: {len(verts)} verts, {len(idx) // 3} triangles, the file's tree {len(blob)} bytes; "
              f"{hits}/{len(spots)} spots over a sidewalk triangle")
        # 1. the file's own tree, read both ways (header fields at the 2011 offsets: +0x54 nodes, +0x5c min, +0x7c quant)
        n_file = struct.unpack_from("<I", blob, 0x54)[0]
        qmin = struct.unpack_from("<3f", blob, 0x5C)
        quant = struct.unpack_from("<3f", blob, 0x7C)
        good = all(walk(nodes_at(blob, 0xA8, n_file), qmin, quant, verts, idx, x, z) == t
                   for (x, z), t in zip(spots, truth))
        bad = sum(walk(nodes_at(blob, 0xB0, n_file), qmin, quant, verts, idx, x, z) == t and bool(t)
                  for (x, z), t in zip(spots, truth))
        check(f"  the saved tree read at +0xA8 (2008) answers all {len(spots)} rays as brute force; at +0xB0 (2011) "
              f"only {bad}/{hits} of the hits", good and bad < hits // 2)
        # 2. the fix, on the game's own code
        vb = emu.alloc(16 * len(verts))
        mu.mem_write(vb, b"".join(struct.pack("<4f", *v, 0.0) for v in verts))
        ib = emu.alloc(4 * len(idx))
        mu.mem_write(ib, struct.pack(f"<{len(idx)}I", *idx))
        iva = emu.alloc(0x40)
        emu.call(0x00519BA0, iva, [len(idx) // 3, ib, 12, len(verts), vb, 16])
        shape = emu.alloc(0x50)
        sp = STK - 0x800
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_EAX, shape)
        mu.reg_write(UC_X86_REG_EDI, iva)
        mu.reg_write(UC_X86_REG_ESI, 0)
        emu.stop_at = {0x0042E61E}
        mu.emu_start(0x0042E60F, 0, count=200_000_000)
        at = mu.reg_read(UC_X86_REG_EIP)
        bvh = emu.u32(shape + 0x34)
        owns, quantized = mu.mem_read(shape + 0x39, 1)[0], mu.mem_read(shape + 0x38, 1)[0]
        check(f"  patched path: back at {at:#x}, eax = the shape, stack kept; tree {bvh:#x} owned {owns} quantized "
              f"{quantized}", at == 0x0042E61E and mu.reg_read(UC_X86_REG_EAX) == shape
              and mu.reg_read(UC_X86_REG_ESP) == sp and bvh != 0 and owns == 1 and quantized == 1)
        if not bvh:
            continue
        n = emu.u32(bvh + 0x54)
        data = emu.u32(bvh + 0x4C)
        qmin2 = struct.unpack("<3f", mu.mem_read(bvh + 0x5C, 12))
        quant2 = struct.unpack("<3f", mu.mem_read(bvh + 0x7C, 12))
        nodes = nodes_at(bytes(mu.mem_read(data, 16 * n)), 0, n)
        same = all(walk(nodes, qmin2, quant2, verts, idx, x, z) == t for (x, z), t in zip(spots, truth))
        check(f"  the fresh tree ({n} nodes) answers all {len(spots)} wheel rays exactly as brute force "
              f"({hits} on a sidewalk, {len(spots) - hits} beside)", same and n > 0)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
