r"""tgap.py - LIVE test of the dirt join fix (2026-11-22, player's list item 3) on the SCRATCH COPY EditorTest.
    py tgap.py setup | run (default) | clean
  N  tool 1, type Dirt: road A (270, -150) -> (340, -150), then road B from (305, -115) ending on A's outer shoulder
     (z = -150 + 4.5): pictures; the saved world is scanned offline afterwards (cargo dirtgaps with GAP_DATA)
  F  Fix junctions (F) aimed at the player's gaps (-70, 610), (233, -104), (700, -545): road meshes there change
  S  Ctrl+S
Takes the foreground about 2 minutes."""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ARG = sys.argv[1] if len(sys.argv) > 1 else ""
sys.argv = sys.argv[:1]
sys.path.insert(0, HERE)
import tbed as TB  # noqa: E402  (setup / clean / helpers; its own ARG is empty here)

B, B2, T = TB.B, TB.B2, TB.T
LOG = TB.LOG
KEY_R, KEY_F = 1000 + 0x52, 1000 + 0x46


def main():
    B.MODE = "new"
    B.setup()
    TB.say("=== tgap (dirt joins) ===")
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        if not g.front():
            g.front()
        TB.check("the editor started", bool(g.u(B.SHAPE_AT)))

        # ---- N: two dirt roads, B ending on A's outer shoulder
        g.press(TB.TOOL1)
        time.sleep(0.5)
        g.press(KEY_R)                        # match -> asphalt
        time.sleep(0.3)
        g.press(KEY_R)                        # asphalt -> dirt
        time.sleep(0.3)
        v0 = TB.road_verts(g, 305.0, -150.0)
        TB.two_clicks(g, (270.0, -150.0), (340.0, -150.0))
        g.tap(0x0D)
        time.sleep(2.0)
        v1 = TB.road_verts(g, 305.0, -150.0)
        TB.check(f"N  road A laid ({v0} -> {v1} vertices in its part)", v1 > v0)
        TB.two_clicks(g, (305.0, -115.0), (305.0, -145.5))
        g.tap(0x0D)
        time.sleep(2.0)
        v2 = TB.road_verts(g, 305.0, -150.0)
        TB.check(f"N  road B laid ({v1} -> {v2})", v2 > v1)
        B2.aim_down(g, 305.0, -150.0, 30.0)
        g.shot("g1_dirt_t_on_shoulder.png")

        # ---- F: Fix junctions at the player's gaps
        for (x, z) in [(-70.0, 610.0), (233.0, -104.0), (700.0, -545.0)]:
            before = TB.road_verts(g, x, z)
            B2.aim_down(g, x, z, 30.0)
            g.shot(f"g2_before_{int(x)}_{int(z)}.png")
            g.press(KEY_F)
            time.sleep(2.5)
            after = TB.road_verts(g, x, z)
            TB.say(f"   F  ({x:.0}, {z:.0}): road vertices in the part {before} -> {after}")
            g.shot(f"g3_after_{int(x)}_{int(z)}.png")

        # ---- S: save
        g.tap(0x53, 0x11)
        time.sleep(8.0)
        g.shot("g4_saved.png")
    finally:
        g.end()
    TB.say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(HERE, "tgap.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    if ARG == "setup":
        TB.setup()
    elif ARG == "clean":
        TB.shutil.rmtree(TB.DST)
        print("deleted", TB.DST)
    else:
        main()
