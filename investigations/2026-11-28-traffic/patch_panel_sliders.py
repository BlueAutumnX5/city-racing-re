r"""patch_panel_sliders.py - 2026-11-28: the 4 distance sliders on the panel (rows under the `view` extra, next to the
traffic distances): Render distance, Collision static / cars / streetlights. Atomic: backup once -> temp -> py_compile
-> child test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

SUBS = [
    ('''SUB_ROWS = {"view": ("trafcars", "trafspawn", "trafdespawn", "trafrender"),''',
     '''SUB_ROWS = {"view": ("trafcars", "trafspawn", "trafdespawn", "trafrender", "viewdist", "physstatic", "physcars",
                     "physlamps"),'''),
    ('''    "trafrender": ("Traffic render distance", 20, "%.0f"),
''', '''    "trafrender": ("Traffic render distance", 20, "%.0f"),
    "viewdist": ("Render distance (the whole world)", 200, "%.0f"),
    "physstatic": ("Solid: buildings, trees, rocks within", 10, "%.0f"),
    "physcars": ("Solid: traffic and racers within", 10, "%.0f"),
    "physlamps": ("Solid: streetlights, loose objects within", 10, "%.0f"),
'''),
    ('''    "tmpool": "How many tyre-mark strips the game keeps at once''',
     '''    "viewdist": "How far you can see the world, in metres (600..2400 in steps of 200, normal 1600; the original game: 600)."
                "\\n\\nEverything follows it: the land and its city blocks, buildings, trees, the far end of the view and the "
                "fog (it starts at three quarters of it, never later than 1200 m). Higher = more to draw: lower FPS and more "
                "memory. 1600 is what you have played with; above it is untested - go one step at a time. 2400 m shows the "
                "whole map.",
    "physstatic": "How far from the camera buildings, the city blocks, trees and rocks are SOLID, in metres (20..600, normal "
                  "250; the original game: 20).\\n\\nBeyond it, traffic and racers drive straight through them (you are "
                  "always close enough). Higher = more solid things for the physics to check every frame: it costs CPU. "
                  "Traffic only lives as far as its despawn distance; racers can be anywhere.",
    "physcars": "How far from the camera traffic cars and racers are SOLID, in metres (20..600, normal 250; the original "
                "game: 20).\\n\\nBeyond it a car has no body and drives through buildings and other cars. Police cars are "
                "always solid (the game's own rule), and so is any car touching a bridge or another car.",
    "physlamps": "How far from the camera streetlights and loose objects (chairs, tables, ramps, race billboards) are SOLID, "
                 "in metres (20..600, normal 160; the original game: 20).\\n\\nBeyond it cars pass through them. One group, "
                 "as you asked on 2026-09-26 ('make the loose objects the same as streetlights').",
    "tmpool": "How many tyre-mark strips the game keeps at once'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert '"physlamps"' not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_sliders.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".sliders.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    probe = ("print('rows', m.SUB_ROWS['view']); "
             "print('all known', all(n in m.racemod.VALUED and n in m.VALUE_ROWS and n in m.VALUE_TIPS "
             "for n in m.SUB_ROWS['view']))")
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0 or "all known True" not in r.stdout:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
