r"""tbatch1.py - LIVE test of batch 1 on the SCRATCH COPY D:\Projects Overflow\City Racing EditorTest (never the player's
Editor copy, which is only copied). Run once per build, A/B:
    py tbatch1.py old     the player's current editor (game_old.exe a5e4ae96 + crworld_old.dll d2269edd)
    py tbatch1.py new     the new build (game_new.exe + crworld_new.dll)
Measured (by reading the game's memory, nothing simulated):
  A  the physics land copy (shape [0x0255D1C4] +0x44, rows reversed) equals the map at start (new: the DLL's own check too)
  B  the fly camera put 6 m UNDER the ground: pushed up (old) / left there (new, F3 off) / pushed up after F3 (new)
  C  the camera 100 m up, looking up at the volcano (146 m): the volcano part's view flag part+0x110 and a picture
  D  a 1.2 s Raise stroke on a shipped city road: the physics copy after the stroke and after Ctrl+Z; then the traffic
     bodies on the raised stretch for 45 s: riding the NEW ground or the OLD one
  E  (new only) tool 8's B switch at a fence bridge: land under the deck kept (B on) / shaped (B off)
Takes the foreground for about 3 minutes. Pictures + tbatch1_<mode>.txt go next to this script."""
import json
import math
import os
import shutil
import struct
import sys
import time

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-12-build\livetest")
import tlive_lib as T  # noqa: E402

MODE = sys.argv[1] if len(sys.argv) > 1 else "new"
assert MODE in ("old", "new")
T.DST = DST = r"D:\Projects Overflow\City Racing EditorTest"
T.OUT = OUT = os.path.dirname(os.path.abspath(__file__))
MAP = 0x012D0CE0
SHAPE_AT = MAP + 0x0128C4E4
WORLD_AT = 0x02610028
LAND_N, LAND_LIST = MAP + 0x2158, MAP + 0x1158
FLOOR = T.F + 4 * 15
LOG = []


def say(s):
    print(s, flush=True)
    LOG.append(s)


def check(label, good):
    T.check(label, good)
    LOG.append(f"  {'OK ' if good else 'BAD'} {label}")


def heights(g):
    return g.rd(T.HEIGHTS, 1_440_000)


def phys(g):
    s = g.u(SHAPE_AT)
    return g.rd(g.u(s + 0x44), 1_440_000) if s else b""


def phys_diff(g):
    h, p = heights(g), phys(g)
    if len(p) != 1_440_000:
        return -1
    n = 0
    for r in range(600):
        a, b = h[r * 2400:(r + 1) * 2400], p[(599 - r) * 2400:(600 - r) * 2400]
        if a != b:
            n += sum(a[k:k + 4] != b[k:k + 4] for k in range(0, 2400, 4))
    return n


def ground(hb, x, z):
    H = memoryview(hb).cast("f")
    fx = min(max((x + 1200.0) / 4.0, 0.0), 598.999)
    fz = min(max((1200.0 - z) / 4.0, 0.0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    a = H[r * 600 + c] * (1 - u) + H[r * 600 + c + 1] * u
    b = H[(r + 1) * 600 + c] * (1 - u) + H[(r + 1) * 600 + c + 1] * u
    return a * (1 - v) + b * v


def bodies(g):
    w = g.u(WORLD_AT)
    n, arr = g.u(w + 8), g.u(w + 0x10)
    out = []
    if not w or n > 20000:
        return out
    ptrs = struct.unpack(f"<{n}I", g.rd(arr, 4 * n))
    for o in ptrs:
        if not o or g.u(o + 0xAC) & 3:
            continue
        x, y, z = struct.unpack("<3f", g.rd(o + 0x34, 12))
        out.append((o, x, y, z, g.u(o + 0xB8)))
    return out


def cam_pos(g):
    return struct.unpack("<3f", g.rd(g.u(T.CAMERA) + 0x70, 12))


def put_cam(g, x, y, z, yaw, pitch):
    g.wr(g.u(T.CAMERA) + 0x70, struct.pack("<3f", x, y, z))
    g.wr(T.YAW, struct.pack("<f", yaw))
    g.wr(T.PITCH, struct.pack("<f", pitch))


def yaw_toward(g, x, y, z, dx, dz):
    """the YAW that looks along (dx, dz), found on the live camera (no convention assumed)"""
    best = None
    for k in range(24):
        yaw = -math.pi + k * math.pi / 12
        put_cam(g, x, y, z, yaw, 0.0)
        time.sleep(0.25)
        c = g.u(T.CAMERA)
        e = struct.unpack("<3f", g.rd(c + 0x70, 12))
        a = struct.unpack("<3f", g.rd(c + 0x7C, 12))
        fx, fz = a[0] - e[0], a[2] - e[2]
        d = (fx * dx + fz * dz) / max(1e-6, math.hypot(fx, fz) * math.hypot(dx, dz))
        if best is None or d > best[0]:
            best = (d, yaw)
    return best[1], best[0]


def setup():
    if not os.path.isdir(DST):
        raise SystemExit("make the scratch copy first")
    shutil.copy2(os.path.join(DST, f"game_{MODE}.exe"), os.path.join(DST, "game.exe"))
    shutil.copy2(os.path.join(DST, f"crworld_{MODE}.dll"), os.path.join(DST, "crworld.dll"))


def main():
    setup()
    say(f"=== tbatch1 {MODE} ===")
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        check("the editor started and the map is loaded", bool(g.u(SHAPE_AT)))
        if not g.front():
            say("the game window could not come to the front: click it, the test waits")
            g.front()
        dll = g.module("crworld.dll")
        st = None
        if MODE == "new":
            st = dll + T.export_rva(os.path.join(DST, "crworld.dll"), "CW_PHYS")

        # ---- A
        d0 = phys_diff(g)
        check(f"A  physics land = the map at start: {d0} samples differ", d0 == 0)
        if st:
            s = struct.unpack("<4I", g.rd(st, 16))
            check(f"A  the DLL's own check: state {s[0]} (1 = in step), {s[1]} differed", s[0] == 1 and s[1] == 0)

        # ---- B: the camera under the ground
        H = heights(g)
        gx, gz = 287.0, -150.0
        gy = ground(H, gx, gz)
        put_cam(g, gx, gy - 6.0, gz, 0.0, 0.0)
        trail = []
        for _ in range(6):
            time.sleep(0.25)
            trail.append(cam_pos(g))
        cx_, cy, cz_ = trail[-1]
        gy = ground(H, cx_, cz_)                      # the ground where the camera really is now
        fl = struct.unpack("<f", g.rd(FLOOR, 4))[0]
        say("   camera after the move: " + "  ".join(f"({p[0]:.1f}, {p[1]:.2f}, {p[2]:.1f})" for p in trail)
            + f"; ground there {gy:.2f}")
        g.shot(f"b1_{MODE}_under.png")
        if MODE == "old":
            check(f"B  old: camera put 6 m under the ground is pushed up to {cy:.2f} (ground {gy:.2f}, FLOOR {fl:g})",
                  cy > gy + 1.0)
        else:
            check(f"B  new: FLOOR {fl:g} at start, the camera stays under the ground: {cy:.2f} (ground {gy:.2f})",
                  fl < -1000 and cy < gy - 3.0)
            g.tap(0x72)
            time.sleep(1.2)
            p2, fl2 = cam_pos(g), struct.unpack("<f", g.rd(FLOOR, 4))[0]
            gy2 = ground(H, p2[0], p2[2])
            check(f"B  new: F3 -> FLOOR {fl2:g}, the camera pushed up to {p2[1]:.2f} (ground {gy2:.2f})",
                  fl2 == 1.5 and p2[1] > gy2 + 1.0)
            g.tap(0x72)
            time.sleep(0.5)
            check(f"B  new: F3 again -> FLOOR {struct.unpack('<f', g.rd(FLOOR, 4))[0]:g}",
                  struct.unpack("<f", g.rd(FLOOR, 4))[0] < -1000)

        # ---- C: the volcano, looking up
        px, pz, top = 624.0, -532.0, ground(H, 624.0, -532.0)
        cx, cy_, cz = px, 100.0, pz - 118.0
        yaw, dot = yaw_toward(g, cx, cy_, cz, 0.0, 1.0)
        put_cam(g, cx, cy_, cz, yaw, 0.9)
        time.sleep(2.0)
        n = g.u(LAND_N)
        flags = {}
        if 0 < n <= 1024:
            for p in struct.unpack(f"<{n}I", g.rd(LAND_LIST, 4 * n)):
                xx, zz = struct.unpack("<II", g.rd(p, 8))
                flags[(xx, zz)] = (g.u(p + 0x110), struct.unpack("<24f", g.rd(p + 0x5350, 96)))
        part = (int((px + 1200) // 120), int((1200 - pz) // 120))
        v, corners = flags.get(part, (None, ()))
        ys = sorted({round(corners[3 * k + 1], 1) for k in range(8)}) if corners else []
        g.shot(f"c1_{MODE}_volcano_up.png")
        say(f"   volcano top {top:.1f} m at part {part}; camera at {cy_:.0f} m looking north (yaw {yaw:.2f}, dot {dot:.2f}), "
            f"pitch up 0.9; land list {n} parts; that part's flag {v}, corner y {ys}")
        if MODE == "old":
            check(f"C  old: the volcano part is NOT drawn when looking up (flag {v}, box y {ys})", v == 0 and ys == [0.0, 80.0])
        else:
            check(f"C  new: the volcano part IS drawn when looking up (flag {v}, box y {ys})", v == 1 and ys == [-40.0, 260.0])

        # ---- D: raise a city road, watch the traffic
        rx, rz = 178.0, -402.0
        H0 = heights(g)
        put_cam(g, rx, ground(H0, rx, rz) + 30.0, rz, 0.0, -1.39)
        time.sleep(1.5)
        g.tap(0x38)                       # tool 8
        time.sleep(0.5)
        cxs, cys, w, h = g.client()
        g.move(w // 2, h // 2)
        T.U.mouse_event(2, 0, 0, 0, 0)
        time.sleep(1.2)
        T.U.mouse_event(4, 0, 0, 0, 0)
        time.sleep(2.0)
        H1 = heights(g)
        f0, f1 = memoryview(H0).cast("f"), memoryview(H1).cast("f")
        moved = [i for i in range(360000) if f0[i] != f1[i]]
        up = max((f1[i] - f0[i] for i in moved), default=0.0)
        check(f"D  the stroke raised {len(moved)} samples, up to {up:.2f} m", len(moved) > 20 and up > 2.0)
        d1 = phys_diff(g)
        if MODE == "new":
            check(f"D  new: physics land = the map after the stroke ({d1} differ)", d1 == 0)
        else:
            say(f"   old: after the stroke the physics land differs from the map in {d1} samples (the ghost)")
        hits = []
        t_end = time.time() + 45.0
        while time.time() < t_end:
            for o, x, y, z, s in bodies(g):
                lift = ground(H1, x, z) - ground(H0, x, z)
                # raised more than any car's centre of mass sits over its wheels (a bus ~2 m): a body riding the OLD land
                # there has its centre INSIDE the new land, one riding the new land has it above
                if lift > 2.5:
                    hits.append((o, y - ground(H1, x, z), y - ground(H0, x, z), lift))
            time.sleep(0.25)
        cars = len({h_[0] for h_ in hits})
        on_new = sum(1 for _, dn, _, _ in hits if dn >= 0.0)
        under = sum(1 for _, dn, do, _ in hits if dn < 0.0)
        per = {}
        for o, dn, do, lift in hits:
            per.setdefault(o, []).append(dn)
        g.shot(f"d1_{MODE}_raised_road.png")
        say(f"   traffic on the raised stretch (land up > 2.5 m) in 45 s: {len(hits)} samples of {cars} bodies; "
            f"centre above the new land {on_new}, inside it {under}")
        for o, v in per.items():
            say(f"     body {o:#x}: {len(v)} samples, centre over the new land {min(v):+.2f} .. {max(v):+.2f} m")
        if len(hits) < 20 or cars < 2:
            check(f"D  enough traffic crossed the raised stretch to judge ({len(hits)} samples, {cars} bodies)", False)
        elif MODE == "new":
            check(f"D  new: {on_new} of {len(hits)} samples ride the NEW land", on_new >= 0.95 * len(hits))
        else:
            check(f"D  old: {under} of {len(hits)} samples drive INSIDE the raised land, on the old one (the bug)",
                  under >= 0.5 * len(hits))
        g.tap(0x5A, 0x11)                 # Ctrl+Z
        time.sleep(1.5)
        H2 = heights(g)
        check("D  undo puts every height back exactly", H2 == H0)
        if MODE == "new":
            d2 = phys_diff(g)
            check(f"D  new: physics land = the map after undo ({d2} differ)", d2 == 0)
            s = struct.unpack("<4I", g.rd(st, 16))
            say(f"   DLL counters: state {s[0]}, start diff {s[1]}, samples synced {s[2]}, bodies woken {s[3]}")

        # ---- E: tool 8's B at a fence bridge (new only)
        if MODE == "new":
            # the player's unrolled fence copy of Type-02 S130 @ 54 % length, on the cliff: its position (916.04, 830.56) is the
            # middle of the FIRST deck end and the deck runs 70 m along look - pos (0.990, -0.142): aim at its middle
            fx_, fz_ = 916.04 + 0.9896 * 35.0, 830.56 - 0.1416 * 35.0
            res = {}
            for keep in (True, False):
                if not keep:
                    g.tap(0x42)
                    time.sleep(0.5)
                Hb = heights(g)
                put_cam(g, fx_, ground(Hb, fx_, fz_) + 30.0, fz_, 0.0, -1.39)
                time.sleep(1.5)
                g.move(w // 2, h // 2)
                T.U.mouse_event(2, 0, 0, 0, 0)
                time.sleep(0.6)
                T.U.mouse_event(4, 0, 0, 0, 0)
                time.sleep(2.0)
                Ha = heights(g)
                fb, fa = memoryview(Hb).cast("f"), memoryview(Ha).cast("f")
                c0, r0 = int((fx_ + 1200) / 4), int((1200 - fz_) / 4)
                core = [r * 600 + c for r in range(r0 - 1, r0 + 2) for c in range(c0 - 1, c0 + 2)]
                res[keep] = (sum(fa[i] != fb[i] for i in core), sum(fa[i] != fb[i] for i in range(360000)))
                g.shot(f"e1_new_fence_keep_{int(keep)}.png")
                g.tap(0x5A, 0x11)
                time.sleep(1.5)
            say(f"   fence deck middle ({fx_:.1f}, {fz_:.1f}): B on -> {res[True][0]}/9 samples under it moved "
                f"({res[True][1]} in all); B off -> {res[False][0]}/9 ({res[False][1]} in all)")
            check("E  B on keeps the land under the deck, B off shapes it", res[True][0] == 0 and res[False][0] == 9)
            g.tap(0x42)
            check(f"E  everything undone: the physics land still = the map ({phys_diff(g)} differ)", phys_diff(g) == 0)
    finally:
        g.end()
    say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(OUT, f"tbatch1_{MODE}.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    main()
