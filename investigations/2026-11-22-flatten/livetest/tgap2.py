r"""tgap2.py - LIVE: Fix junctions with the F KEY and the cursor on the map (as the player does), at (233, -104) on the scratch copy
(EditorTest, already holding tgap's saved run). Part 11_10's road vertex count before / after, then Ctrl+S."""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
BUTTON = len(sys.argv) > 1 and sys.argv[1] == "button"
sys.argv = sys.argv[:1]
sys.path.insert(0, HERE)
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T


def main():
    B.MODE = "new"
    B.setup()
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        g.front()
        g.press(TB.TOOL1)
        time.sleep(0.5)
        B2.aim_at(g, 226.0, -110.0, alt=30.0)
        before = TB.road_verts(g, 226.0, -110.0)
        g.shot("g5_before.png")
        if BUTTON:
            g.press(1000 + 0x46)              # the panel's 'Fix junctions  F' button: the mouse is on the panel, the aim = the camera
        else:
            cx, cy, w, h = g.client()
            g.move(w // 2, h // 2)            # cursor on the map, at the gap
            time.sleep(0.5)
            g.tap(0x46)                       # F
        time.sleep(3.0)
        after = TB.road_verts(g, 226.0, -110.0)
        g.shot("g6_after_button.png" if BUTTON else "g6_after_key_f.png")
        TB.check(f"F {'BUTTON' if BUTTON else 'key, cursor on the gap'} rebuilt the junction (part 11_10 road vertices {before} -> {after})", after != before)
        g.tap(0x53, 0x11)
        time.sleep(8.0)
    finally:
        g.end()
    print(f"{sum(T.OK)}/{len(T.OK)}")


if __name__ == "__main__":
    main()
