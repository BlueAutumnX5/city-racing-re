r"""tbed.py - LIVE test of the road bed (2026-11-22, player's list items 5 + 8) on the SCRATCH COPY
D:\Projects Overflow\City Racing EditorTest (a fresh copy of the player's Editor copy; never the Editor copy itself).
    py tbed.py setup   make the scratch copy (robocopy), stage the new crworld.dll (rust\crworld\target\i686...\release)
    py tbed.py         run (takes the foreground about 2 minutes; the RE game must be closed)
    py tbed.py clean   delete the scratch copy
Measured by reading the game's memory (heights, the road meshes' vertex counts), nothing simulated:
  A  tool 8 Level road (Side: Carry), two clicks on the player's placed road at (982, 347) -> (1024, 350) (lean 14 % offline):
     lean across before / after, how many land samples moved, Ctrl+Z gives back the land byte for byte, Ctrl+Y the bed again
  P  the same with C (Side: Pull), undone: the land beside the road moves more than with Carry
  F  tool 1, G (Ground: Flatten), a road on open ground (287, -150) -> (330, -132): land levelled across under it, the road
     mesh grew; Ctrl+Z gives back land AND road; Ctrl+Y both again
  S  Ctrl+S; the saved scratch World.pak is then audited offline (cargo bedcheck with BED_DATA)
Pictures + tbed.txt next to this script."""
import math
import os
import shutil
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ARG = sys.argv[1] if len(sys.argv) > 1 else ""
sys.argv = sys.argv[:1]  # tbatch1 reads its own mode word from the command line at import
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-19-editor-list\livetest")
import tbatch1 as B  # noqa: E402
import tbatch2 as B2  # noqa: E402  (aim_at, centre_click, part_ptr)

T = B.T
T.OUT = HERE
SRC = r"D:\Projects Overflow\City Racing Editor"
DST = r"D:\Projects Overflow\City Racing EditorTest"
DLL = r"D:\Projects Overflow\City Racing Work\rust\crworld\target\i686-pc-windows-msvc\release\crworld.dll"
LOG = []

# CW_UI button codes (ui::code)
TOOL1, TOOL8 = 101, 108
SHAPE_LEVEL = 200 + 11          # terrain::Shape::ALL[11] = LevelRoad
KEY_G, KEY_C = 1000 + 0x47, 1000 + 0x43

ROAD_A = ((982.34, 346.63), (1024.33, 349.56), 6.0)     # bedcheck SPOTS, road from (966, 357), half 6
OPEN = ((287.0, -150.0), (330.0, -132.0), 7.0)            # open ground used by the 11-07 terrain tests; asphalt half 7


def say(s):
    print(s, flush=True)
    LOG.append(s)


def check(label, good):
    T.check(label, good)
    LOG.append(f"  {'OK ' if good else 'BAD'} {label}")


def lean(hb, a, b, half):
    """the land's worst lean across a straight stretch a -> b (per metre across), at 9 points along its middle"""
    d = (b[0] - a[0], b[1] - a[1])
    l = math.hypot(*d)
    d = (d[0] / l, d[1] / l)
    n = (d[1], -d[0])
    worst = 0.0
    for k in range(1, 10):
        t = 0.1 + 0.08 * k
        p = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
        hl = B.ground(hb, p[0] + n[0] * half, p[1] + n[1] * half)
        hr = B.ground(hb, p[0] - n[0] * half, p[1] - n[1] * half)
        worst = max(worst, abs(hl - hr) / (2 * half))
    return worst


def diff(h0, h1):
    """land samples that differ, and the biggest move"""
    a, b = memoryview(h0).cast("f"), memoryview(h1).cast("f")
    n, most = 0, 0.0
    for i in range(360000):
        if a[i] != b[i]:
            n += 1
            most = max(most, abs(a[i] - b[i]))
    return n, most


def road_verts(g, x, z):
    xx, zz = int((x + 1200) // 120), int((1200 - z) // 120)
    p = B2.part_ptr(g, xx, zz)
    return g.u(p + 0x2C4 + 16) if p else -1


def two_clicks(g, a, b):
    H = B.heights(g)
    for p in (a, b):
        B2.aim_at(g, p[0], p[1], alt=20.0, y_target=B.ground(H, p[0], p[1]) + 0.15)
        B2.centre_click(g)
        time.sleep(1.0)


def setup():
    if os.path.isdir(DST):
        raise SystemExit("the scratch copy already exists: py tbed.py clean first")
    r = subprocess.run(["robocopy", SRC, DST, "/E", "/NFL", "/NDL", "/NJH", "/NJS", "/R:1", "/W:1"])
    if r.returncode >= 8:
        raise SystemExit(f"robocopy failed ({r.returncode})")
    shutil.copy2(os.path.join(DST, "game.exe"), os.path.join(DST, "game_new.exe"))
    shutil.copy2(DLL, os.path.join(DST, "crworld_new.dll"))
    print("scratch copy ready:", DST)


def main():
    B.MODE = "new"
    B.setup()
    say("=== tbed (road bed) ===")
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        if not g.front():
            g.front()
        check("the editor started", bool(g.u(B.SHAPE_AT)))

        # ---- A: Level road, Side: Carry
        a, b, half = ROAD_A
        g.press(TOOL8)
        time.sleep(0.5)
        check("A  tool 8 has the 'Level road' shape button", g.press(SHAPE_LEVEL))
        time.sleep(0.5)
        h0 = B.heights(g)
        two_clicks(g, a, b)
        time.sleep(2.0)
        h1 = B.heights(g)
        n, most = diff(h0, h1)
        l0, l1 = lean(h0, a, b, half), lean(h1, a, b, half)
        say(f"   A  {n} land samples moved, most {most:.2f} m; lean across {l0 * 100:.1f} % -> {l1 * 100:.1f} %")
        check("A  Level road levelled the road across (under 2 %)", n > 0 and l1 < 0.02 and l1 < l0)
        B2.aim_down(g, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 45.0)
        g.shot("a1_levelled_carry.png")
        g.tap(0x5A, 0x11)                     # Ctrl+Z
        time.sleep(2.0)
        check("A  Ctrl+Z gives the land back byte for byte", B.heights(g) == h0)
        g.tap(0x59, 0x11)                     # Ctrl+Y
        time.sleep(2.0)
        check("A  Ctrl+Y makes the same bed again", B.heights(g) == h1)

        # ---- P: the same with Side: Pull, then undone
        g.tap(0x5A, 0x11)
        time.sleep(2.0)
        check("P  the C button is there (Side switch)", g.press(KEY_C))
        time.sleep(0.5)
        g.press(SHAPE_LEVEL)
        time.sleep(0.3)
        two_clicks(g, a, b)
        time.sleep(2.0)
        hp = B.heights(g)
        npull, mpull = diff(h0, hp)
        say(f"   P  Pull: {npull} land samples moved, most {mpull:.2f} m (Carry: {n}, most {most:.2f} m); lean {lean(hp, a, b, half) * 100:.1f} %")
        check("P  Pull also levels the road across", lean(hp, a, b, half) < 0.02)
        B2.aim_down(g, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 45.0)
        g.shot("p1_levelled_pull.png")
        g.tap(0x5A, 0x11)
        time.sleep(2.0)
        check("P  undone: land as before", B.heights(g) == h0)
        g.press(KEY_C)                        # back to Carry; the Carry bed is made again by hand (a new step clears redo)
        time.sleep(0.3)
        g.press(SHAPE_LEVEL)
        time.sleep(0.3)
        two_clicks(g, a, b)
        time.sleep(2.0)
        check("P  Carry bed made again for the save", B.heights(g) == h1)

        # ---- F: tool 1, Ground: Flatten
        fa, fb, fhalf = OPEN
        g.press(TOOL1)
        time.sleep(0.5)
        check("F  tool 1 has the 'Ground' switch (G)", g.press(KEY_G))
        time.sleep(0.5)
        h2 = B.heights(g)
        v0 = road_verts(g, fa[0], fa[1])
        two_clicks(g, fa, fb)
        g.tap(0x0D)                           # Enter: lay the road
        time.sleep(2.5)
        h3 = B.heights(g)
        v1 = road_verts(g, fa[0], fa[1])
        n3, m3 = diff(h2, h3)
        la, lb = lean(h2, fa, fb, fhalf), lean(h3, fa, fb, fhalf)
        say(f"   F  {n3} land samples moved, most {m3:.2f} m; lean across {la * 100:.1f} % -> {lb * 100:.1f} %; road vertices {v0} -> {v1}")
        check("F  a road was laid on a levelled bed", v1 > v0 and n3 > 0 and lb < 0.02)
        B2.aim_down(g, (fa[0] + fb[0]) / 2, (fa[1] + fb[1]) / 2, 40.0)
        g.shot("f1_flatten_road.png")
        g.tap(0x5A, 0x11)
        time.sleep(2.0)
        check("F  Ctrl+Z takes back the road AND its bed", B.heights(g) == h2 and road_verts(g, fa[0], fa[1]) == v0)
        g.tap(0x59, 0x11)
        time.sleep(2.0)
        check("F  Ctrl+Y puts both back", B.heights(g) == h3 and road_verts(g, fa[0], fa[1]) == v1)

        # ---- S: save
        g.tap(0x53, 0x11)
        time.sleep(8.0)
        g.shot("s1_saved.png")
    finally:
        g.end()
    say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(HERE, "tbed.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    if ARG == "setup":
        setup()
    elif ARG == "clean":
        shutil.rmtree(DST)
        print("deleted", DST)
    else:
        main()
