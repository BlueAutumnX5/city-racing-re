r"""tbrush3.py - pictures only (scratch copy): the volcano road at (683, -545) before and after a kept-level Smooth stroke, and after the
same stroke with roads like land, from a camera above the land wherever it stands (tbrush2's camera stood inside the slope)."""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv = sys.argv[:1]
sys.path.insert(0, HERE)
import tbrush2 as K  # noqa: E402

TR, TB, B, B2, T = K.TR, K.TB, K.B, K.B2, K.T


def view(g, name):
    H = B.heights(g)
    s, a = K.STEEP, K.ALONG
    eye_xz = (s[0] - a[0] * 24.0, s[1] - a[1] * 24.0)
    y = max(B.ground(H, *eye_xz), B.ground(H, *s)) + 7.0
    yaw, _ = B.yaw_toward(g, eye_xz[0], y, eye_xz[1], a[0], a[1])
    B.put_cam(g, eye_xz[0], y, eye_xz[1], yaw, -0.22)
    time.sleep(1.5)
    g.shot(name)


def main():
    B.MODE = "new"
    B.setup()
    g = TR.start()
    try:
        g.press(108)
        time.sleep(0.5)
        g.press(K.SMOOTH)
        time.sleep(0.5)
        h0 = B.heights(g)
        view(g, "m0_before.png")
        K.smooth_stroke(g)
        print(f"kept level: lean {K.lean(h0) * 100:.1f} % -> {K.lean(B.heights(g)) * 100:.1f} %")
        view(g, "m1_kept_level.png")
        TR.undo(g)
        g.press(K.KEY_C)
        time.sleep(0.4)
        K.smooth_stroke(g)
        print(f"like land: lean {K.lean(h0) * 100:.1f} % -> {K.lean(B.heights(g)) * 100:.1f} %")
        view(g, "m2_like_land.png")
        TR.undo(g)
        print("land back:", B.heights(g) == h0)
    finally:
        g.end()


if __name__ == "__main__":
    main()
