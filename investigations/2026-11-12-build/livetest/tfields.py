"""Short live debug of the gizmo number fields on a scratch copy: pictures of the message line after each step."""
import os, shutil, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib.util
spec = importlib.util.spec_from_file_location("tl", os.path.join(os.path.dirname(os.path.abspath(__file__)), "tlive_lib.py"))
tl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tl)

DLL = r"D:\Projects Overflow\City Racing Work\rust\crworld\target\i686-pc-windows-msvc\release\crworld.dll"
if os.path.isdir(tl.DST):
    shutil.rmtree(tl.DST)
shutil.copytree(tl.SRC, tl.DST)
shutil.copy(DLL, os.path.join(tl.DST, "crworld.dll"))
g = tl.Game()
try:
    time.sleep(35)
    g.front()
    cx, cy, w, h = g.client()
    mid = (w // 2, h // 2)
    tl.aim(g, 287.0, -150.0, 40.0)
    g.tap(0x34)
    time.sleep(2.0)
    g.move(*mid)
    g.tap(0x4E)
    time.sleep(0.8)
    g.click(*mid)
    g.shot("f0_placed.png")
    print("buttons:", sorted(int(round(b[4])) for b in g.buttons()))
    for i, (code, val) in enumerate([(500, "290"), (503, "45"), (504, "10"), (505, "20"), (506, "150")]):
        ok = g.press(code)
        time.sleep(0.4)
        g.shot(f"f{i + 1}a_pressed_{code}.png")
        g.type(val)
        g.shot(f"f{i + 1}b_typed_{code}.png")
        g.tap(0x0D)
        time.sleep(1.0)
        g.shot(f"f{i + 1}c_enter_{code}.png")
        print(code, "pressed", ok)
finally:
    g.end()
    shutil.rmtree(tl.DST, ignore_errors=True)
