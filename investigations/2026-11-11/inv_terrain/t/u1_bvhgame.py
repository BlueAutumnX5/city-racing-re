"""Run the GAME's own code (factory exe, Unicorn) on real MeshShape.dat blobs:
  0x524ef0 btQuantizedBvh::deSerializeInPlace(buf, size + 0x20, 0)   (as 0x42e4fe calls it, size + 0x5224a0's 0x20)
  0x523c10 btQuantizedBvh::reportAabbOverlappingNodex(cb, &min, &max) (as processAllTriangles 0x5199b8 calls it)
Query boxes centred on MeshShape vertices (+-1, 2.5, 6 m). Count callbacks and whether (part, tri) are valid.
Then the SAME blob with 8 bytes inserted at +0xA8 (nodes moved to +0xB0, where the game reads them): count again.
Read-only: the exe image comes from racemod.BACKUP; nothing is written."""
import os, sys, struct
import numpy as np
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
import racemod
from common import *
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import *

exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
mu = Uc(UC_ARCH_X86, UC_MODE_32)
mu.mem_map(0x400000, 0x2400000)
mu.mem_write(0x400000, exe[:0x1000])
for b, v, r, rs in secs:
    mu.mem_write(b, exe[r:r + min(rs, v)])
STACK, BUF, DATA, STUB, END = 0x10000000, 0x20000000, 0x30000000, 0x40000000, 0x40001000
mu.mem_map(STACK, 0x100000)
mu.mem_map(BUF, 0x400000)
mu.mem_map(DATA, 0x10000)
mu.mem_map(STUB, 0x2000)
mu.mem_write(STUB, b"\xC2\x08\x00")  # processNode(part, tri): ret 8
mu.mem_write(END, b"\xF4")
hits = []


def hook(uc, addr, size, ud):
    if addr == STUB:
        sp = uc.reg_read(UC_X86_REG_ESP)
        part, tri = struct.unpack("<ii", uc.mem_read(sp + 4, 8))
        hits.append((part, tri))


mu.hook_add(UC_HOOK_CODE, hook, begin=STUB, end=STUB)
# fake callback object: vtable [dtor, processNode]
mu.mem_write(DATA, struct.pack("<I", DATA + 0x100))
mu.mem_write(DATA + 0x100, struct.pack("<II", STUB, STUB))


def call(fn, args, ecx=0):
    sp = STACK + 0xF0000
    frame = struct.pack("<I", END) + b"".join(struct.pack("<I", a & 0xFFFFFFFF) for a in args)
    sp -= len(frame)
    mu.mem_write(sp, frame)
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.reg_write(UC_X86_REG_ECX, ecx)
    mu.emu_start(fn, END, count=5_000_000)
    return mu.reg_read(UC_X86_REG_EAX)


def run(blob, verts, nt, halves=(1.0, 2.5, 6.0), step=3):
    mu.mem_write(BUF, b"\0" * (len(blob) + 0x40))
    mu.mem_write(BUF, blob)
    bvh = call(0x524EF0, [BUF, len(blob) + 0x20, 0])
    if bvh == 0:
        return dict(deser=0)
    q = calls = good = bad = 0
    for c in verts[::step, :3]:
        for h in halves:
            mu.mem_write(DATA + 0x200, struct.pack("<4f", c[0] - h, c[1] - h, c[2] - h, 0) + struct.pack("<4f", c[0] + h, c[1] + h, c[2] + h, 0))
            hits.clear()
            call(0x523C10, [DATA, DATA + 0x200, DATA + 0x210], ecx=bvh)
            q += 1
            calls += bool(hits)
            for p, t in hits:
                if p == 0 and 0 <= t < nt:
                    good += 1
                else:
                    bad += 1
    return dict(deser=1, queries=q, queries_with_callbacks=calls, valid_leaf_calls=good, invalid_leaf_calls=bad)


W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
pick = sys.argv[1:] or [names[0], "Data/Landscape/05_14/MeshShape.dat", "Data/Landscape/11_10/MeshShape.dat", names[-1]]
for n in pick:
    if n not in W:
        continue
    b = W[n]
    size = struct.unpack_from("<I", b, 0)[0]
    blob = b[4:4 + size]
    p = 4 + size
    nv, ni = struct.unpack_from("<II", b, p)
    V = np.frombuffer(b, "<f4", nv * 4, p + 8).reshape(nv, 4)
    nt = ni // 3
    print(n, "tris", nt)
    print("  shipped blob (nodes at +0xA8):     ", run(blob, V, nt))
    fixed = blob[:0xA8] + b"\0" * 8 + blob[0xA8:]
    print("  same blob, nodes moved to +0xB0:   ", run(fixed, V, nt))

