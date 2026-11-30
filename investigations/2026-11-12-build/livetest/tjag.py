"""Live A/B: the player's dirt road (middle stretch) seen in tool 4, then after opening tool 5 (Ground), same camera."""
import os, shutil, sys, time, importlib.util
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("tl", os.path.join(here, "tlive_lib.py"))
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
    tl.aim(g, 215.0, -140.0, 40.0)
    g.tap(0x34)
    time.sleep(2.0)
    g.shot("j1_tool4.png")
    g.tap(0x35)
    time.sleep(2.0)
    g.shot("j2_tool5.png")
    g.tap(0x34)
    time.sleep(2.0)
    g.shot("j3_back_to_tool4.png")
    g.tap(0x31)
    time.sleep(2.0)
    g.shot("j4_tool1.png")
finally:
    g.end()
    shutil.rmtree(tl.DST, ignore_errors=True)
print("done")
