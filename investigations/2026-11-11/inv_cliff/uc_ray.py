"""Unicorn end-to-end proof of the WHEEL path: the factory exe's btDefaultVehicleRaycaster::castRay
(0x538400) -> btCollisionWorld::rayTest (0x51e8f0: getAabb + inline btRayAabb gate, then rayTestSingle)
against the game's own btHeightfieldTerrainShape built exactly as 0x430850 builds it, from the
PLAYER'S AltitudeMap (RE install World.pak), rows reversed like the copy loop at 0x4308a0.
Fake world = {+8 count 1, +0x10 -> [obj]}; obj +4 transform (origin -2,0,2), +0xa4 broadphase handle
(+4 filter group 1), +0xa8 shape, +0xcc = 1 (castRay's 'has a body' test at 0x53849b).
Each probe casts a vertical ray from ground+UP to ground-DOWN (a wheel ray) and reports hit or miss.
Run with the factory multiplier 2.0 and the proposed 5.0."""
import struct, sys, os, math
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "inv_survey"))
import x
import common as C
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_MEM_UNMAPPED
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX, UC_X86_REG_FS_BASE, UC_X86_REG_EIP

STOP = 0x00001000
HEAP = 0x10000000
alt_ed = C.pmap(C.RE, "World")["Data/Landscape/AltitudeMap.dat"]
alt_st = C.pmap(C.ST, "World")["Data/Landscape/AltitudeMap.dat"]
H = struct.unpack("<360000f", alt_ed)
HF = struct.unpack("<360000f", alt_st)


def land(hm, x_, z_):
    """GetExactAltitude-style land height: triangles split (r+1,c)-(r,c+1) (flipQuadEdges)."""
    c = (x_ + 1200) / 4.0
    r = (1200 - z_) / 4.0
    c0, r0 = int(math.floor(c)), int(math.floor(r))
    fx, fz = c - c0, r - r0
    h = lambda rr, cc: hm[min(max(rr, 0), 599) * 600 + min(max(cc, 0), 599)]
    a, b, d, e = h(r0, c0), h(r0, c0 + 1), h(r0 + 1, c0), h(r0 + 1, c0 + 1)
    if fx + fz <= 1:
        return a + (b - a) * fx + (d - a) * fz
    return e + (d - e) * (1 - fx) + (b - e) * (1 - fz)


def make(k):
    mu = Uc(UC_ARCH_X86, UC_MODE_32)
    mu.mem_map(0x400000, 0x2400000)
    for b, v, r, rs in x.secs:
        mu.mem_write(b, x.exe[r:r + min(rs, v)])
    mu.mem_map(0, 0x10000)
    mu.mem_map(HEAP, 0x400000)
    mu.mem_map(0x20000000, 0x1000)  # FS (TEB)
    mu.reg_write(UC_X86_REG_FS_BASE, 0x20000000)
    mu.mem_write(0x20000000, struct.pack("<I", 0xFFFFFFFF))
    # heightfield data: dst row j = src row 599-j (0x4308a0 loop)
    data = HEAP + 0x200000
    rows = [alt_ed[(599 - j) * 2400:(600 - j) * 2400] for j in range(600)]
    mu.mem_write(data, b"".join(rows))
    shape = HEAP + 0x180000
    call(mu, 0x525b10, shape, [600, 600, data, 80.0 * k, 1, 1, 1])
    vt = struct.unpack("<I", mu.mem_read(shape, 4))[0]
    vec = HEAP + 0x170000
    mu.mem_write(vec, struct.pack("<4f", 4.0, 1.0, 4.0, 0.0))
    call(mu, struct.unpack("<I", mu.mem_read(vt + 0x14, 4))[0], shape, [vec])
    obj = HEAP + 0x160000
    mu.mem_write(obj, bytes(0x200))
    mu.mem_write(obj + 4, struct.pack("<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -2.0, 0.0, 2.0, 0))
    handle = HEAP + 0x161000
    mu.mem_write(handle, struct.pack("<IHH", 0, 1, 0xFFFF) + bytes(0x40))
    mu.mem_write(obj + 0xa4, struct.pack("<II", handle, shape))
    mu.mem_write(obj + 0xcc, struct.pack("<I", 1))
    world = HEAP + 0x150000
    arr = HEAP + 0x151000
    mu.mem_write(world, bytes(0x100))
    mu.mem_write(arr, struct.pack("<I", obj))
    mu.mem_write(world + 8, struct.pack("<I", 1))
    mu.mem_write(world + 0x10, struct.pack("<I", arr))
    rc = HEAP + 0x140000
    mu.mem_write(rc, struct.pack("<II", 0x569110, world))
    return mu, rc


def call(mu, fn, ecx, args):
    sp = HEAP + 0x100000
    data = struct.pack("<I", STOP) + b"".join(struct.pack("<I", a) if isinstance(a, int) else struct.pack("<f", a) for a in args)
    sp -= len(data)
    mu.mem_write(sp, data)
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.reg_write(UC_X86_REG_ECX, ecx)
    mu.emu_start(fn, STOP, count=50_000_000)
    return mu.reg_read(UC_X86_REG_EAX)


def cast(mu, rc, frm, to):
    pf, pt, res = HEAP + 0x130000, HEAP + 0x130100, HEAP + 0x130200
    mu.mem_write(pf, struct.pack("<4f", *frm, 0))
    mu.mem_write(pt, struct.pack("<4f", *to, 0))
    mu.mem_write(res, bytes(0x40))
    hit = call(mu, 0x538400, rc, [pf, pt, res])
    r = struct.unpack("<9f", mu.mem_read(res, 36))
    return hit, r


PROBES = [
    ("factory map max (600,672), 80.000 m", 600.0, 672.0),
    ("long-bridge top end, ground", 1046.291, 783.959),
    ("Cliff B plateau centre", 1022.9, 820.6),
    ("Cliff A top, new map max (876,836)", 876.0, 836.0),
    ("Type-04 end on Cliff A", 921.22, 829.05),
    ("Type-04 start on Cliff B", 985.787, 820.473),
]


def thresholds():
    """Find spots on the cliff walls just under and over 81 m."""
    out = []
    want = [80.6, 80.9, 81.1, 81.4, 81.8, 82.5, 83.5]
    for w in want:
        best = None
        for r in range(80, 130):
            for c in range(500, 580):
                h = H[r * 600 + c]
                if best is None or abs(h - w) < abs(best[0] - w):
                    best = (h, c, r)
        h, c, r = best
        out.append((f"cliff vertex near {w} m", 4 * c - 1200.0, 1200.0 - 4 * r))
    return out


for k in (2.0, 5.0):
    mu, rc = make(k)
    print(f"=== heightfield maxHeight = MaxAlt 80 x {k:g} = {80 * k:g}  (AABB y +-{40 * k + 1:g})")
    for name, px, pz in PROBES + thresholds():
        g = land(H, px, pz)
        for up, down in ((0.6, 0.3), (1.0, 1.0)):
            hit, r = cast(mu, rc, (px, g + up, pz), (px, g - down, pz))
            hp = r[1] if hit else None
            print(f"  {name:42s} ground {g:7.3f} (factory {land(HF, px, pz):6.2f})  ray {g + up:7.2f} -> {g - down:7.2f}: "
                  + (f"HIT y={hp:.3f}" if hit else "MISS (no terrain)"))
