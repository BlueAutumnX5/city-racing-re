r"""tload.py - the saved scratch world loads: start the editor on EditorTest, wait until the map + camera are up, picture, close."""
import os
import sys
import time

sys.argv = sys.argv[:1]
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-flatten\livetest")
import tbed as TB  # noqa: E402

B, T = TB.B, TB.T
T.OUT = os.path.dirname(os.path.abspath(__file__))
B.MODE = "new"
B.setup()
g = T.Game()
try:
    ok = False
    for _ in range(240):
        if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
            ok = True
            break
        time.sleep(0.5)
    time.sleep(10.0)
    g.front()
    g.shot("l1_loaded.png")
    TB.check("the repaired world loads and the editor runs", ok and g.p.poll() is None)
finally:
    g.end()
print(f"{sum(T.OK)}/{len(T.OK)}")
