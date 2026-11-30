"""Live proof of the sawtooth: G pressed in tool 5, with the installed DLL (G reaches the game) and the new one (G swallowed)."""
import os, shutil, sys, time, importlib.util
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("tl", os.path.join(here, "tlive_lib.py"))
tl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tl)
NEW = r"D:\Projects Overflow\City Racing Work\rust\crworld\target\i686-pc-windows-msvc\release\crworld.dll"
for tag, dll in [("old", None), ("new", NEW)]:
    if os.path.isdir(tl.DST):
        shutil.rmtree(tl.DST)
    shutil.copytree(tl.SRC, tl.DST)
    if dll:
        shutil.copy(dll, os.path.join(tl.DST, "crworld.dll"))
    g = tl.Game()
    try:
        time.sleep(35)
        g.front()
        tl.aim(g, 215.0, -140.0, 40.0)
        g.tap(0x35)
        time.sleep(1.5)
        g.shot(f"k_{tag}_before_G.png")
        g.tap(0x47)
        time.sleep(1.5)
        g.shot(f"k_{tag}_after_G.png")
    finally:
        g.end()
shutil.rmtree(tl.DST, ignore_errors=True)
from PIL import Image
ims = [Image.open(os.path.join(here, f"k_{t}_{w}_G.png")).crop((0, 300, 1920, 1080)).resize((960, 390)) for t in ("old", "new") for w in ("before", "after")]
out = Image.new("RGB", (1920, 780))
for i, im in enumerate(ims):
    out.paste(im, ((i % 2) * 960, (i // 2) * 390))
out.save(os.path.join(here, "jag_proof.png"))
print("done")
