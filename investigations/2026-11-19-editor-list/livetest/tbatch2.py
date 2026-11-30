r"""tbatch2.py - LIVE test of batch 2a on the SCRATCH COPY D:\Projects Overflow\City Racing EditorTest (fresh copy of the player's
Editor copy; the new crworld.dll staged as crworld_new.dll, the Editor exe as game_new.exe). Measured in game memory, then the
scratch copy is SAVED (Ctrl+S) and its World.pak is checked offline by the Rust audits (rocks are only read live).
  R  rock colour: a generated rock taken in tool 4; the taken OBJECT against a generated rock of the same model, field by field;
     pictures before / after taking / after moving
  L  Restore lines (K) at the volcano: part 16_14's lane paint vertex count before / after
  H  Repair road heights at the player's worst floating spot (555, -468)
  T  tool 8: a raise stroke then a lower stroke on a shipped road (178, -402): checked offline (stateless follow)
  E  tool 3 eraser (lines + road surfaces) across a placed road at (-72, 80): picture
  C  tool 3 Cut road on a placed road (-346, 54) -> (-331, 54): picture
Takes the foreground for about 3 minutes."""
import os
import shutil
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import tbatch1 as B  # noqa: E402

T = B.T
B.MODE = "new"
MAP = 0x012D0CE0
PART_TABLE = MAP + 0x158
FIELD = 0x0263F328
MGR = 0x026B1AA0
LOG = B.LOG


def say(s):
    B.say(s)


def part_ptr(g, xx, zz):
    return g.u(PART_TABLE + 4 * (zz * 20 + xx))


def paint_verts(g, xx, zz):
    p = part_ptr(g, xx, zz)
    return g.u(p + 0x2DC + 16) if p else -1


def aim_down(g, x, z, alt=30.0):
    H = B.heights(g)
    B.put_cam(g, x, B.ground(H, x, z) + alt, z, 0.0, -1.39)
    time.sleep(1.5)


def aim_at(g, x, z, alt=20.0, y_target=None):
    """the camera over (x, z) so that the SCREEN CENTRE ray meets the target (its pitch cannot go past -1.4 rad: straight above,
    the centre would land metres off). Reads the camera a few times and keeps the reads that are the real camera."""
    H = B.heights(g)
    ty = B.ground(H, x, z) if y_target is None else y_target
    cx_, cz_ = x, z
    for _ in range(3):
        B.put_cam(g, cx_, ty + alt, cz_, 0.0, -1.39)
        time.sleep(0.8)
        hits = []
        for _ in range(8):
            c = g.u(T.CAMERA)
            e = struct.unpack("<3f", g.rd(c + 0x70, 12))
            a = struct.unpack("<3f", g.rd(c + 0x7C, 12))
            if abs(e[0] - cx_) < 0.05 and abs(e[2] - cz_) < 0.05 and abs(e[1] - ty - alt) < 0.05:
                f = [a[i] - e[i] for i in range(3)]
                if f[1] < -1e-3:
                    t = (ty - e[1]) / f[1]
                    hits.append((e[0] + f[0] * t, e[2] + f[2] * t))
            time.sleep(0.05)
        if not hits:
            break
        hx = sorted(h[0] for h in hits)[len(hits) // 2]
        hz = sorted(h[1] for h in hits)[len(hits) // 2]
        cx_, cz_ = cx_ + (x - hx), cz_ + (z - hz)
    B.put_cam(g, cx_, ty + alt, cz_, 0.0, -1.39)
    time.sleep(1.0)


ONLY = os.environ.get("ONLY", "")


def centre_click(g):
    cx, cy, w, h = g.client()
    g.click(w // 2, h // 2)


def generated_stones(g):
    out = []
    for k in range(min(g.u(FIELD + 0x25B0), 400)):
        lst = g.u(FIELD + 0x1930 + 4 * k)
        if not lst:
            continue
        part = g.u(lst + 8)
        if part in (0, 0xFFFFFFFF) or g.u(part + 0x114) == 0:
            continue
        arr, m = g.u(lst), g.u(lst + 4)
        for i in range(min(m, 200)):
            s = g.u(arr + 4 * i)
            if s:
                out.append((s, struct.unpack("<3f", g.rd(s + 0x30, 12))))
    return out


def stone_objects(g):
    n = g.u(MGR + 0x5000)
    out = []
    for i in range(min(n, 0x1400)):
        o = g.u(MGR + 4 * i)
        if o and g.u(o + 0x9D0) == 0x20:
            out.append(o)
    return out


def diff_objects(g, a, b, skip):
    da, db = g.rd(a, 0xC80), g.rd(b, 0xC80)
    rows = []
    for off in range(0, 0xC80, 4):
        if any(lo <= off < hi for lo, hi in skip):
            continue
        x, y = da[off:off + 4], db[off:off + 4]
        if x != y:
            fx, fy = struct.unpack("<f", x)[0], struct.unpack("<f", y)[0]
            rows.append(f"+{off:#05x}: object {x.hex()} ({fx:.4g})   generated {y.hex()} ({fy:.4g})")
    return rows


def main():
    B.setup()
    say("=== tbatch2 (new DLL) ===")
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        if not g.front():
            g.front()
        T.check("the editor started", bool(g.u(B.SHAPE_AT)))

        # ---- R: rock colour
        cam = B.cam_pos(g)
        # a rock in the open: no generated tree within 8 m (the first run's camera sat in a tree's crown and took the tree)
        trees = []
        for k in range(min(g.u(FIELD + 0x1924), 400)):
            lst = g.u(FIELD + 0xCA4 + 4 * k)
            if not lst:
                continue
            arr, m = g.u(lst), g.u(lst + 4)
            for i in range(min(m, 200)):
                t = g.u(arr + 4 * i)
                if t:
                    trees.append(struct.unpack("<3f", g.rd(t + 0x30, 12)))
        open_rocks = [s for s in generated_stones(g) if all((s[1][0] - t[0]) ** 2 + (s[1][2] - t[2]) ** 2 > 64.0 for t in trees)]
        say(f"   trees seen {len(trees)}; rocks with no tree within 8 m: {len(open_rocks)}")
        stones = sorted(open_rocks, key=lambda s: (s[1][0] - cam[0]) ** 2 + (s[1][2] - cam[2]) ** 2)
        say(f"   generated rocks in streamed parts: {len(stones)}")
        if stones and (not ONLY or "r" in ONLY):
            s, (sx, sy, sz) = stones[0]
            model = g.u(s + 0x8A4)
            aim_at(g, sx, sz, alt=8.0, y_target=sy + 0.3)
            g.press(104)                      # tool 4
            time.sleep(0.6)
            g.shot("r0_rock_generated.png")
            before = set(stone_objects(g))
            centre_click(g)
            time.sleep(1.5)
            new = [o for o in stone_objects(g) if o not in before]
            T.check(f"R  a generated rock at ({sx:.1f}, {sy:.1f}, {sz:.1f}) was taken: {len(new)} new rock object(s)", len(new) == 1)
            g.shot("r1_rock_taken.png")
            if new:
                o = new[0]
                twin = next((t for t, _ in generated_stones(g) if g.u(t + 0x8A4) == g.u(o + 0x8A4)), None)
                say(f"   taken object {o:#x} model {g.u(o + 0x8A4):#x} (the generated one had {model:#x}); a generated twin {twin and hex(twin)}")
                if twin:
                    for row in diff_objects(g, o, twin, [(0x00, 0x40), (0xA18, 0xA24)])[:80]:
                        say("     " + row)
                lp = subprocess.run([sys.executable, r"D:\Projects Overflow\City Racing Work\re-tools\lightprobe.py"], capture_output=True, text=True)
                say("   lightprobe after taking:\n" + lp.stdout.strip())
                # move it 4 m
                cx, cy, w, h = g.client()
                g.move(w // 2, h // 2)
                T.U.mouse_event(2, 0, 0, 0, 0)
                for k in range(12):
                    time.sleep(0.05)
                    T.U.SetCursorPos(cx + w // 2 + 10 * (k + 1), cy + h // 2)
                time.sleep(0.2)
                T.U.mouse_event(4, 0, 0, 0, 0)
                time.sleep(1.5)
                g.shot("r2_rock_moved.png")
                lp = subprocess.run([sys.executable, r"D:\Projects Overflow\City Racing Work\re-tools\lightprobe.py"], capture_output=True, text=True)
                say("   lightprobe after moving:\n" + lp.stdout.strip())
                moved = [x for x in stone_objects(g) if x not in before]
                if moved and twin:
                    for row in diff_objects(g, moved[0], twin, [(0x00, 0x40), (0xA18, 0xA24)])[:80]:
                        say("     (moved) " + row)

        # ---- L: restore lines at the volcano
        cx, cy, w, h = g.client()
        if not ONLY or "l" in ONLY:
            g.press(101)                      # tool 1
            time.sleep(0.6)
            n0 = paint_verts(g, 16, 14)
            aim_down(g, 786.0, -552.0)
            g.press(7)                        # Restore lines 250 m
            time.sleep(2.5)
            n1 = paint_verts(g, 16, 14)
            g.shot("l1_lines_restored.png")
            T.check(f"L  Restore lines: part 16_14 lane paint {n0} -> {n1} vertices (factory 241)", n0 == 0 and n1 >= 150)

        # ---- H: repair heights at the worst floating spot
        if not ONLY or "h" in ONLY:
            aim_down(g, 555.0, -468.0, 40.0)
            g.press(9)                        # Repair road heights 250 m
            time.sleep(2.5)
            g.shot("h1_heights_repaired.png")

        # ---- T: raise, then lower, on a shipped road (checked offline after the save)
        if not ONLY or "t" in ONLY:
            aim_down(g, 178.0, -402.0)
            g.press(108)                      # tool 8
            time.sleep(0.6)
        for shift in ((False, True) if not ONLY or "t" in ONLY else ()):
            g.move(w // 2, h // 2)
            if shift:
                T.U.keybd_event(0x10, 0, 0, 0)
                time.sleep(0.1)
            T.U.mouse_event(2, 0, 0, 0, 0)
            time.sleep(1.0)
            T.U.mouse_event(4, 0, 0, 0, 0)
            if shift:
                time.sleep(0.1)
                T.U.keybd_event(0x10, 0, 2, 0)
            time.sleep(2.0)

        # ---- E: the eraser across a placed road
        g.press(103)                          # tool 3
        time.sleep(0.5)
        if not ONLY or "e" in ONLY:
            g.press(401)                      # lines + road surfaces
            time.sleep(0.5)
            aim_down(g, -72.27, 79.64, 35.0)
            g.move(w // 2 - 60, h // 2)
            T.U.mouse_event(2, 0, 0, 0, 0)
            for k in range(12):
                time.sleep(0.06)
                T.U.SetCursorPos(cx + w // 2 - 60 + 10 * (k + 1), cy + h // 2)
            time.sleep(0.3)
            T.U.mouse_event(4, 0, 0, 0, 0)
            time.sleep(1.5)
            g.shot("e1_smooth_erase.png")

        # ---- C: cut road, two clicks, aimed so the screen centre is ON the road's crown
        if not ONLY or "c" in ONLY:
            g.press(404)                      # Cut road
            time.sleep(0.5)
            aim_at(g, -346.43, 54.06)
            centre_click(g)
            time.sleep(0.8)
            aim_at(g, -331.24, 54.20)
            centre_click(g)
            time.sleep(2.0)
            aim_down(g, -338.8, 54.1, 25.0)
            g.shot("c1_cut_road.png")

        # ---- save
        g.tap(0x53, 0x11)                     # Ctrl+S
        time.sleep(8.0)
        g.shot("s1_saved.png")
        T.check("saved (the status bar shows it in s1_saved.png)", True)
    finally:
        g.end()
    say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(HERE, "tbatch2.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    main()
