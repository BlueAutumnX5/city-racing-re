r"""tbrush2.py - LIVE test (2026-11-27, player: softer look-patch edges + "the smooth brush won't affect the road by smoothing the road
with the cliffs ... making the car roll over") on the SCRATCH COPY EditorTest (tbed.py setup makes it; deleted after).
    py tbrush2.py        takes the foreground about 4 minutes; the RE game must be closed
  K  tool 8 Smooth, "Roads kept level" (C, on): a 3 s stroke over the volcano road at (683, -545) (25.7 m of land rise beside it in
     24 m; offline: plain 91.8 % lean, kept 0.1 %). The road's lean across (land 4 m each side of its crown, at the spot and 8 m
     along each way) before / after, read from the game's heights; the physics copy the wheels read agrees; Ctrl+Z = byte for byte
  P  the same stroke with C off (Roads like land): the old behaviour leans it (for comparison), undone
  L  tool 5 Road look, asphalt, brush 6 m, a stroke on the placed dirt road at (1020, 350): its part gets more vertices (rows a
     metre apart), Ctrl+Z / Ctrl+Y; a close picture of the patch's ends
  R  Ctrl+S, restart: the part's vertex count as saved
Pictures + tbrush2.txt next to this script."""
import os
import struct
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv = sys.argv[:1]
sys.path.insert(0, HERE)
import tbrush as TR  # noqa: E402

TB, B, B2, T = TR.TB, TR.B, TR.B2, TR.T
T.OUT = HERE
LOG = TB.LOG

STEEP = (683.0, -545.0)
ACROSS = (0.996, 0.092)
ALONG = (-ACROSS[1], ACROSS[0])
PA = (1020.0, 350.0)
SMOOTH = 200 + 2          # terrain::Shape::ALL[2]
KEY_C = 1000 + 0x43


def lean(hb):
    worst = 0.0
    for k in (-8.0, 0.0, 8.0):
        p = (STEEP[0] + ALONG[0] * k, STEEP[1] + ALONG[1] * k)
        a = B.ground(hb, p[0] + ACROSS[0] * 4.0, p[1] + ACROSS[1] * 4.0)
        b = B.ground(hb, p[0] - ACROSS[0] * 4.0, p[1] - ACROSS[1] * 4.0)
        worst = max(worst, abs(a - b) / 8.0)
    return worst


def hold(g, secs):
    cx, cy, w, h = g.client()
    g.move(w // 2, h // 2)
    T.U.mouse_event(2, 0, 0, 0, 0)
    time.sleep(secs)
    T.U.mouse_event(4, 0, 0, 0, 0)
    time.sleep(2.5)


def side_view(g, name):
    H = B.heights(g)
    eye = (STEEP[0] - ALONG[0] * 26.0, B.ground(H, STEEP[0], STEEP[1]) + 3.0, STEEP[1] - ALONG[1] * 26.0)
    yaw, _ = B.yaw_toward(g, eye[0], eye[1], eye[2], ALONG[0], ALONG[1])
    B.put_cam(g, eye[0], eye[1], eye[2], yaw, -0.05)
    time.sleep(1.5)
    g.shot(name)


def smooth_stroke(g):
    B2.aim_at(g, STEEP[0], STEEP[1], alt=30.0)
    hold(g, 3.0)


def main():
    B.MODE = "new"
    B.setup()
    TB.say("=== tbrush2 (soft look patch + Smooth keeps roads level) ===")
    g = TR.start()
    try:
        TB.check("the editor started", bool(g.u(B.SHAPE_AT)))
        # ---- K: Smooth, roads kept level
        g.press(108)
        time.sleep(0.5)
        TB.check("K  tool 8 has the Smooth shape button", g.press(SMOOTH))
        time.sleep(0.5)
        TB.check("K  Smooth shows 'Roads kept level  C', lit", TR.lit(g, KEY_C))
        h0 = B.heights(g)
        side_view(g, "k0_steep_road_before.png")
        l0 = lean(h0)
        smooth_stroke(g)
        h1 = B.heights(g)
        l1 = lean(h1)
        n1, most1 = TB.diff(h0, h1)
        TB.say(f"   K  kept level: {n1} land samples smoothed (most {most1:.2f} m); road lean {l0 * 100:.1f} % -> {l1 * 100:.1f} %")
        TB.check("K  the stroke smoothed the land round the road", n1 > 20)
        TB.check("K  the road did not lean (under 2.5 %, and not more than 1 point over before)", l1 < 0.025 and l1 <= l0 + 0.01)
        TB.check(f"K  the wheels' physics copy agrees with the heights ({B.phys_diff(g)} samples differ)", B.phys_diff(g) == 0)
        side_view(g, "k1_steep_road_kept_level.png")
        TR.undo(g)
        TB.check("K  Ctrl+Z gives the land back byte for byte", B.heights(g) == h0)
        # ---- P: the same with roads like land (the old Smooth)
        g.press(108)
        time.sleep(0.4)
        TB.check("P  C switches to 'Roads like land' (not lit)", g.press(KEY_C) and not TR.lit(g, KEY_C))
        time.sleep(0.4)
        smooth_stroke(g)
        h2 = B.heights(g)
        l2 = lean(h2)
        TB.say(f"   P  like land: road lean {l0 * 100:.1f} % -> {l2 * 100:.1f} % (kept level gave {l1 * 100:.1f} %)")
        TB.check("P  the old Smooth leans the road a lot more", l2 > l1 + 0.05)
        side_view(g, "k2_steep_road_like_land.png")
        TR.undo(g)
        TB.check("P  undone: land as before", B.heights(g) == h0)
        g.press(108)
        time.sleep(0.4)
        g.press(KEY_C)
        time.sleep(0.4)
        TB.check("P  C back on: Roads kept level", TR.lit(g, KEY_C))

        # ---- L: the soft look patch
        g.press(105)
        time.sleep(0.6)
        for _ in range(3):
            g.tap(TR.VK_LB)                              # [ : 12 -> 6 m
        g.tap(0x56)                                      # V: Road look
        g.tap(0x58)                                      # X: asphalt
        v0 = TR.nverts(g, PA)
        b0, b1 = TR.brush_at(g, PA)
        v1 = TR.nverts(g, PA)
        TB.say(f"   L  road part vertices {v0} -> {v1}")
        TB.check("L  the look stroke cut the road into finer rows (more vertices) and rebuilt it", v1 > v0 and b1 != b0)
        B2.aim_at(g, PA[0], PA[1], alt=14.0)
        time.sleep(1.0)
        g.shot("l1_soft_patch_close.png")
        TR.undo(g)
        TB.check(f"L  Ctrl+Z: the road as it was ({TR.nverts(g, PA)} vertices)", TR.nverts(g, PA) == v0)
        TR.redo(g)
        TB.check(f"L  Ctrl+Y: the patch again ({TR.nverts(g, PA)} vertices)", TR.nverts(g, PA) == v1)
        g.tap(0x56)                                      # V: back to Ground (Opacity, Tint, Ground)
        g.tap(0x56)
        g.tap(0x56)
        # ---- R: save
        g.tap(0x53, 0x11)
        time.sleep(10.0)
        g.shot("l2_saved.png")
    finally:
        g.end()
    g = TR.start()
    try:
        v2 = TR.nverts(g, PA)
        TB.check(f"R  after a restart the road part has {v2} vertices (saved {v1})", v2 == v1)
        B2.aim_at(g, PA[0], PA[1], alt=14.0)
        time.sleep(1.0)
        g.shot("l3_soft_patch_after_restart.png")
    finally:
        g.end()
    TB.say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(HERE, "tbrush2.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    main()
