r"""patch_racemod_sliders.py - 2026-11-28 evening, the player's 4 distance sliders (asked 2026-11-26: collision distance
for static objects, for moving objects, for streetlights, and an overall Render Distance; 11-28: "then the 4 sliders ...
Please do it yourself"). racemod: STATIC_PHYS / CAR_PHYS / LAMP_PHYS + set_phys, set_view_distance, 4 VALUED rows.
Defaults = today's values, so an untouched panel builds the SAME game.exe. Atomic: backup once -> temp -> py_compile ->
child test-import (defaults identical + a changed value lands) -> os.replace. CRLF kept (racemod.py is CRLF)."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "racemod.py")

SUBS = [
    ('''RENDER_RANGE = (60.0, 1100.0)
''', '''RENDER_RANGE = (60.0, 1100.0)
# The player's distance sliders (asked 2026-11-26, built 2026-11-28): the RENDER distance is VIEW_DISTANCE above (multiples of
# 200, Game.ini Distance = M/200 - 1), and three COLLISION distances around the camera - how far things still have a Bullet
# body (beyond it a car drives through them; the game had 20 m for all of them):
#   STATIC_PHYS  buildings (bldphys), the city blocks' chunk collision (chunkcol), trees + rocks (objphys)
#   CAR_PHYS     traffic and racers' own bodies (carphys; police always have one, the game's own rule)
#   LAMP_PHYS    streetlights AND loose objects (decorphys: GTYPE 0x400 lamp posts + 0x200 chairs, ramps, race
#                billboards) - one group since the player's 2026-09-26 "make the loose objects the same as streetlights"
# Defaults = the values used since 2026-09-26 (byte-identical builds). Bodies grow ~ distance^2: 250 m peaked at 1388 of the
# 32766 the broadphase holds (physwatch 09-26); 600 m ~ 6x that.
STATIC_PHYS = 250.0
CAR_PHYS = 250.0
LAMP_PHYS = 160.0
PHYS_RANGE = (20.0, 600.0)
VIEW_RANGE = (600.0, 2400.0)                     # 2400 = the whole 20 x 120 m map
'''),
    ('''    FOG_START = 1200.0
''', '''    FOG_START = min(1200.0, 0.75 * MASTER)       # 2026-11-28 render slider: never past the view itself (1200 at 1600)
'''),
    ('''        ("chunkcol",  250.0, "chunk building-collision radius (was 20)"),
        ("objphys",   PHYS_RADIUS, "tree / rock physics radius (was 20; 60 until 2026-09-26)"),''',
     '''        ("chunkcol",  STATIC_PHYS, "chunk building-collision radius (was 20)"),
        ("objphys",   STATIC_PHYS, "tree / rock physics radius (was 20; 60 until 2026-09-26)"),'''),
    ('''        ("carphys",   PHYS_RADIUS, "traffic/racer collision body within (was 20, 60 in states 3/4)"),
        ("bldphys",   PHYS_RADIUS, "standalone building collision body within (was 20)"),
        ("decorphys", LOOSE_PHYS,  "loose object/ramp/billboard/lamp collision within (was 20)"),''',
     '''        ("carphys",   CAR_PHYS, "traffic/racer collision body within (was 20, 60 in states 3/4)"),
        ("bldphys",   STATIC_PHYS, "standalone building collision body within (was 20)"),
        ("decorphys", LAMP_PHYS,  "loose object/ramp/billboard/lamp collision within (was 20)"),'''),
    ('''# ---- glow: light-glow batches big enough for `view` (and a 2005 overflow fixed) -------
''', '''def set_view_distance(v):
    """(Re)build `view` for the render distance (metres, a multiple of 200 in VIEW_RANGE): far plane, fog, chunks,
    the object / light caps and Game.ini Distance all follow it (see VIEW_DISTANCE)."""
    global VIEW_DISTANCE
    lo, hi = VIEW_RANGE
    v = float(v)
    if not lo <= v <= hi or v % 200:
        raise ValueError(f"render distance {v:g} m is not a multiple of 200 in {lo:g}..{hi:g}")
    VIEW_DISTANCE = v
    PATCHES["view"] = _view()


def set_phys(static=None, cars=None, lamps=None):
    """(Re)build `view` for the three collision distances (metres, PHYS_RANGE): static things, cars, streetlights +
    loose objects."""
    global STATIC_PHYS, CAR_PHYS, LAMP_PHYS
    lo, hi = PHYS_RANGE
    for v, what in ((static, "static"), (cars, "cars"), (lamps, "streetlights")):
        if v is not None and not lo <= float(v) <= hi:
            raise ValueError(f"collision distance ({what}) {v} m is outside {lo:g}..{hi:g}")
    if static is not None:
        STATIC_PHYS = float(static)
    if cars is not None:
        CAR_PHYS = float(cars)
    if lamps is not None:
        LAMP_PHYS = float(lamps)
    PATCHES["view"] = _view()


# ---- glow: light-glow batches big enough for `view` (and a 2005 overflow fixed) -------
'''),
    ('''    "trafcars": ("traffic_cars", lambda v: set_traffic(cars=v), lambda: TRAFFIC_CARS, "cars", TRAFFIC_CARS_RANGE, 60),
''', '''    "trafcars": ("traffic_cars", lambda v: set_traffic(cars=v), lambda: TRAFFIC_CARS, "cars", TRAFFIC_CARS_RANGE, 60),
    # the 4 distance sliders (2026-11-28): rows under `view` on the panel
    "viewdist": ("view_distance_m", lambda v: set_view_distance(v), lambda: VIEW_DISTANCE, "m", VIEW_RANGE, 1600.0),
    "physstatic": ("phys_static_m", lambda v: set_phys(static=v), lambda: STATIC_PHYS, "m", PHYS_RANGE, 250.0),
    "physcars": ("phys_cars_m", lambda v: set_phys(cars=v), lambda: CAR_PHYS, "m", PHYS_RANGE, 250.0),
    "physlamps": ("phys_lamps_m", lambda v: set_phys(lamps=v), lambda: LAMP_PHYS, "m", PHYS_RANGE, 160.0),
'''),
]

PROBE = r"""
import struct
v0 = list(m.PATCHES['view'])
m.set_view_distance(1600); m.set_phys(static=250, cars=250, lamps=160)
print('defaults identical', list(m.PATCHES['view']) == v0)
m.set_phys(static=400, cars=300, lamps=200)
blk = [p for p in m.PATCHES['view'] if p[3] == 'view constants block'][0][2]
vals = struct.unpack('<%df' % (len(blk) // 4), blk)
print('changed lands', 400.0 in vals, 300.0 in vals, 200.0 in vals)
m.set_view_distance(2000)
print('master', [p for p in m.PATCHES['view'] if p[0] == 0x00590414][0][2] == struct.pack('<f', 2000.0))
try:
    m.set_view_distance(1700); print('BAD: 1700 accepted')
except ValueError:
    print('1700 refused')
"""


def main():
    raw = open(SRC, "rb").read()
    crlf = b"\r\n" in raw
    s = raw.decode("utf-8").replace("\r\n", "\n")
    assert "set_view_distance" not in s, "already patched"
    bak = os.path.join(INV, "racemod_before_sliders.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".sliders.tmp.py"
    open(tmp, "wb").write((s.replace("\n", "\r\n") if crlf else s).encode("utf-8"))
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);exec(%r)" % (ROOT, tmp, PROBE)], capture_output=True, text=True,
                       cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-2000:])
    ok = r.returncode == 0 and "defaults identical True" in r.stdout and "changed lands True True True" in r.stdout \
        and "master True" in r.stdout and "1700 refused" in r.stdout
    if not ok:
        os.remove(tmp)
        raise SystemExit("child test FAILED - racemod.py untouched")
    os.replace(tmp, SRC)
    print("racemod.py patched; backup", bak)


if __name__ == "__main__":
    main()
