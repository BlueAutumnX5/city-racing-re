r"""tpanel.py - smoke test of the tool 1 panel text with Ground: Flatten on (scratch copy, crworld_new.dll = the build to install)."""
import os
import shutil
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv = sys.argv[:1]
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-19-editor-list\livetest")
import tbatch1 as B  # noqa: E402

T = B.T
T.OUT = HERE
DLL = r"D:\Projects Overflow\City Racing Work\rust\crworld\target\i686-pc-windows-msvc\release\crworld.dll"
shutil.copy2(DLL, os.path.join(T.DST, "crworld_new.dll"))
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
    g.press(101)
    time.sleep(0.5)
    g.shot("k0_panel_follow.png")
    T.check("G pressed", g.press(1000 + 0x47))
    time.sleep(0.8)
    g.shot("k1_panel_flatten.png")
    time.sleep(3.0)
    T.check("the editor is still running after 4 s of panel frames", g.p.poll() is None)
finally:
    g.end()
print(f"{sum(T.OK)}/{len(T.OK)}")
