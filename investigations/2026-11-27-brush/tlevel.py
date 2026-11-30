r"""tlevel.py - LIVE A/B test (2026-11-27, player: "Curve Path and Level Road make the start and the end ... Flat, and ruin my road
if I try to continue a road ... uphill or downhill") on the SCRATCH COPY EditorTest (tbed.py setup; then this script stages the
player's current editor as crworld_old.dll). For each build, from the same world (nothing saved between):
  L  tool 8 Level road twice in a row up the volcano road: a (683.0, -545.0) -> b (677.9, -497.3), then b -> c (661.3, -477.1)
     (c = the hairpin's apex); the road's own climb measured on its crown for 16 m BEFORE a (the road going on downhill, which the
     old ends flattened) and the bend at the joint b
  C  Ctrl+Z twice (the land as it was, byte for byte), then a Curve path clicked a, b, c + Enter: the same measure before a
    py tlevel.py
Pictures + tlevel.txt next to this script."""
import os
import shutil
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv = sys.argv[:1]
sys.path.insert(0, HERE)
import tbrush as TR  # noqa: E402

TB, B, B2, T = TR.TB, TR.B, TR.B2, TR.T
T.OUT = HERE
LOG = TB.LOG

A, Bp, C = (683.01, -545.00), (677.91, -497.28), (661.26, -477.09)
BEFORE_A = [(683.19, -546.99), (683.38, -548.98), (683.57, -550.97), (683.76, -552.96), (683.95, -554.95), (684.14, -556.95), (684.35, -558.93), (684.58, -560.92)]
LEVEL_ROAD, CURVE_PATH = 200 + 11, 200 + 10


def crown(hb, pts):
    return [B.ground(hb, x, z) for x, z in pts]


def click(g, p):
    H = B.heights(g)
    B2.aim_at(g, p[0], p[1], alt=20.0, y_target=B.ground(H, p[0], p[1]) + 0.15)
    B2.centre_click(g)
    time.sleep(1.2)


def side_view(g, name):
    # from below a, looking up the road toward b
    H = B.heights(g)
    eye = (684.9, B.ground(H, 684.9, -566.0) + 4.0, -566.0)
    yaw, _ = B.yaw_toward(g, eye[0], eye[1], eye[2], A[0] - eye[0], A[1] - eye[2])
    B.put_cam(g, eye[0], eye[1], eye[2], yaw, -0.08)
    time.sleep(1.5)
    g.shot(name)


def run(mode):
    B.MODE = mode
    B.setup()
    TB.say(f"--- {mode} build ---")
    g = TR.start()
    res = {}
    try:
        g.press(108)
        time.sleep(0.5)
        h0 = B.heights(g)
        side_view(g, f"v0_{mode}_before.png")
        TB.check(f"{mode}: tool 8 has 'Level road'", g.press(LEVEL_ROAD))
        time.sleep(0.4)
        click(g, A)
        click(g, Bp)
        time.sleep(2.0)
        click(g, Bp)
        click(g, C)
        time.sleep(2.0)
        h1 = B.heights(g)
        before, after = crown(h0, BEFORE_A), crown(h1, BEFORE_A)
        moved = max(abs(p - q) for p, q in zip(before, after))
        n, most = TB.diff(h0, h1)
        TB.say(f"   {mode} L: {n} land samples changed (most {most:.2f} m); the road 2..16 m before a moved at most {moved:.3} m")
        TB.say(f"      crown before a, before: {' '.join(f'{v:.2f}' for v in before)}")
        TB.say(f"      crown before a, after:  {' '.join(f'{v:.2f}' for v in after)}")
        res["level"] = moved
        TB.check(f"{mode} L: the two Level road stretches changed the land", n > 50)
        side_view(g, f"v1_{mode}_level_road.png")
        TR.undo(g)
        TR.undo(g)
        TB.check(f"{mode} C: two Ctrl+Z give the land back byte for byte", B.heights(g) == h0)
        TB.check(f"{mode}: tool 8 has 'Curve path'", g.press(CURVE_PATH))
        time.sleep(0.4)
        click(g, A)
        click(g, Bp)
        click(g, C)
        g.tap(0x0D)
        time.sleep(2.5)
        h2 = B.heights(g)
        after2 = crown(h2, BEFORE_A)
        moved2 = max(abs(p - q) for p, q in zip(before, after2))
        n2, _ = TB.diff(h0, h2)
        TB.say(f"   {mode} C: curve path changed {n2} samples; the road 2..16 m before a moved at most {moved2:.3} m")
        TB.say(f"      crown before a, after:  {' '.join(f'{v:.2f}' for v in after2)}")
        res["curve"] = moved2
        side_view(g, f"v2_{mode}_curve_path.png")
        TR.undo(g)
    finally:
        g.end()
    return res


def main():
    dst = T.DST
    if not os.path.exists(os.path.join(dst, "crworld_old.dll")):
        shutil.copy2(os.path.join(dst, "crworld.dll"), os.path.join(dst, "crworld_old.dll"))
        shutil.copy2(os.path.join(dst, "game.exe"), os.path.join(dst, "game_old.exe"))
    TB.say("=== tlevel (Level road / Curve path ends, old build against new) ===")
    old = run("old")
    new = run("new")
    TB.check(f"Level road: the road before a moved {new['level']:.3f} m with the new ends (old {old['level']:.3f} m)", new["level"] < 0.15 and new["level"] < old["level"] * 0.25)
    TB.check(f"Curve path: the road before a moved {new['curve']:.3f} m with the new ends (old {old['curve']:.3f} m)", new["curve"] < 0.15 and new["curve"] < old["curve"] * 0.25)
    TB.say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(HERE, "tlevel.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    main()
