"""Live: a long bridge over land (chain of pieces) and how its ends meet the ground."""
import os, shutil, sys, time, math, importlib.util
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("tl", os.path.join(here, "tlive_lib.py"))
tl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tl)
NEW = r"D:\Projects Overflow\City Racing Work\rust\crworld\target\i686-pc-windows-msvc\release\crworld.dll"
if os.path.isdir(tl.DST):
    shutil.rmtree(tl.DST)
shutil.copytree(tl.SRC, tl.DST)
shutil.copy(NEW, os.path.join(tl.DST, "crworld.dll"))
before, _ = tl.lists()
g = tl.Game()
try:
    time.sleep(35)
    g.front()
    cx, cy, w, h = g.client()
    H = tl.aim(g, 287.0, -150.0, 450.0, -1.39)
    g.tap(0x36)
    g.click(w // 2, int(h * 0.55))
    g.click(w // 2, int(h * 0.96))
    time.sleep(2.0)
    g.shot("bb1_placed.png")
    g.tap(0x53, 0x11)
    time.sleep(4.0)
    after, names = tl.lists()
    new = [o for o in after if o not in before and "/Bridges/" in o[0]]
    print(len(new), "bridge pieces:", sorted({o[0] for o in new}))
    for o in new:
        print("   pos", [round(v, 2) for v in o[1]], "look", [round(v, 2) for v in o[2]])
    if new:
        # look at the first piece's start from close by
        p = new[0][1]
        tl.aim(g, p[0], p[2] - 25.0, 6.0, -0.25)
        time.sleep(1.5)
        g.tap(0x34)
        time.sleep(1.0)
        g.shot("bb2_end_close.png")
finally:
    g.end()
    shutil.rmtree(tl.DST, ignore_errors=True)
print("done")
