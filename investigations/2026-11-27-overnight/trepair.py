r"""trepair.py - the player's world repairs, done by the editor itself on the SCRATCH COPY EditorTest (a fresh copy of their
Editor copy; tbed.py setup), then saved. The saved world is checked offline before anything goes to the Editor copy.
  1 tool 1 'Restore lines: whole map'      (button code 8)
  2 tool 1 'Repair heights: whole map'     (code 10)
  3 tool 1 F with the cursor on each join gap: (-70, 610), (233, -104), (700, -545)
  4 tool 3 'Restore shipped road' (code 405) at the erased asphalt (491.75, -556.25), (494.25, -607.25)
  5 Ctrl+S
Pictures before / after each spot. About 3 minutes of foreground."""
import os
import sys
import time

sys.argv = sys.argv[:1]
LIVE = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-flatten\livetest"
sys.path.insert(0, LIVE)
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T
T.OUT = os.path.dirname(os.path.abspath(__file__))
JOINS = [(-70.0, 610.0), (233.0, -104.0), (700.0, -545.0)]
# NOT restored (run 1, pictures p0_before_3 / p0_before_4): both were the player's own deliberate edits - a shipped arm cut
# off where the volcano now stands, and an asphalt arm replaced by their dirt road. The restore put asphalt back over them.
ERASED = []


def centre(g):
    cx, cy, w, h = g.client()
    g.move(w // 2, h // 2)
    return cx, cy, w, h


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
        for i, (x, z) in enumerate(JOINS + ERASED):
            B2.aim_at(g, x, z, alt=30.0)
            g.shot(f"p0_before_{i}.png")
        g.press(TB.TOOL1)
        time.sleep(0.5)
        TB.check("1 Restore lines: whole map pressed", g.press(8))
        time.sleep(15.0)
        g.shot("p1_lines.png")
        TB.check("2 Repair heights: whole map pressed", g.press(10))
        time.sleep(15.0)
        g.shot("p2_heights.png")
        for i, (x, z) in enumerate(JOINS):
            B2.aim_at(g, x, z, alt=30.0)
            centre(g)
            time.sleep(0.4)
            g.tap(0x46)                                     # F, the cursor on the gap
            time.sleep(3.0)
            g.shot(f"p3_join_{i}.png")
        g.press(103)                                        # tool 3
        time.sleep(0.4)
        TB.check("4 Restore shipped road mode", g.press(405))
        time.sleep(0.4)
        for i, (x, z) in enumerate(ERASED):
            B2.aim_at(g, x, z, alt=30.0)
            cx, cy, w, h = centre(g)
            T.U.mouse_event(2, 0, 0, 0, 0)
            for k in range(6):
                time.sleep(0.08)
                T.U.SetCursorPos(cx + w // 2 + 4 * (k + 1), cy + h // 2)
            time.sleep(0.3)
            T.U.mouse_event(4, 0, 0, 0, 0)
            time.sleep(2.5)
            g.shot(f"p4_restored_{i}.png")
        g.tap(0x53, 0x11)                                   # Ctrl+S
        time.sleep(15.0)
        g.shot("p5_saved.png")
        TB.check("the editor is still running", g.p.poll() is None)
    finally:
        g.end()
    print(f"{sum(T.OK)}/{len(T.OK)}")


if __name__ == "__main__":
    main()
