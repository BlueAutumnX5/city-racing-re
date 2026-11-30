r"""tcrash.py - LIVE smoke test of the Editor crash fix (stale hover_plant) on the SCRATCH COPY EditorTest
(made by investigations\2026-11-22-flatten\livetest\tbed.py setup, with the new crworld staged as crworld_new.dll).
  1 tool 4, the cursor on a generated stone: the plant pointer is set (orange box)
  2 N: carry a new object (an early-return path of obj_frame) while the camera flies 1 km away and back: parts stream out
    and in, the game frees and makes plants again
  3 Esc, then a click on a stone: it is taken, its part is planted again (every plant of the part freed)
  4 ten more seconds of hovering round there
The game must still run at the end and crworld-crash.txt must not change. No save. About 1.5 minutes of foreground."""
import os
import sys
import time

sys.argv = sys.argv[:1]
LIVE = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-flatten\livetest"
sys.path.insert(0, LIVE)
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T
T.OUT = os.path.dirname(os.path.abspath(__file__))
CRASH = os.path.join(TB.DST, "crworld-crash.txt")


def crash_stamp():
    return os.path.getmtime(CRASH) if os.path.exists(CRASH) else 0.0


def main():
    B.MODE = "new"
    B.setup()
    before = crash_stamp()
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        g.front()
        g.press(104)                                  # tool 4
        time.sleep(0.5)
        stones = B2.generated_stones(g)
        TB.check(f"generated stones streamed in: {len(stones)}", len(stones) > 0)
        cam = B.cam_pos(g)
        s, (sx, sy, sz) = sorted(stones, key=lambda s: (s[1][0] - cam[0]) ** 2 + (s[1][2] - cam[2]) ** 2)[0]
        B2.aim_at(g, sx, sz, alt=8.0, y_target=sy + 0.3)
        cx, cy, w, h = g.client()
        g.move(w // 2, h // 2)                        # hover: the plant pointer is set
        time.sleep(1.0)
        g.shot("c1_hover_stone.png")
        g.tap(0x4E)                                   # N: carry a new object
        time.sleep(1.0)
        for k in range(6):                            # fly away and back while carrying
            far = (sx + 1000.0 * (1 if k % 2 == 0 else 0), sz + 700.0 * (1 if k % 2 == 0 else 0))
            B.put_cam(g, far[0], sy + 30.0, far[1], 0.0, -1.0)
            time.sleep(1.5)
            for j in range(10):
                T.U.SetCursorPos(cx + w // 2 + (j % 5) * 20, cy + h // 2 + (j % 3) * 15)
                time.sleep(0.05)
        B2.aim_at(g, sx, sz, alt=8.0, y_target=sy + 0.3)
        g.tap(0x1B)                                   # Esc: drop the carried object
        time.sleep(0.8)
        stones = B2.generated_stones(g)
        if stones:
            s, (sx, sy, sz) = sorted(stones, key=lambda s: (s[1][0] - sx) ** 2 + (s[1][2] - sz) ** 2)[0]
            B2.aim_at(g, sx, sz, alt=8.0, y_target=sy + 0.3)
            B2.centre_click(g)                        # take it: its part is planted again
            time.sleep(1.5)
        for j in range(40):                           # hover round there
            T.U.SetCursorPos(cx + w // 2 + (j % 8) * 25 - 100, cy + h // 2 + (j % 5) * 20 - 40)
            time.sleep(0.25)
        g.shot("c2_after.png")
        TB.check("the editor is still running", g.p.poll() is None)
        TB.check("no new crworld-crash.txt entry", crash_stamp() == before)
    finally:
        g.end()
    print(f"{sum(T.OK)}/{len(T.OK)}")


if __name__ == "__main__":
    main()
