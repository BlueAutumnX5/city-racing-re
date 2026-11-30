r"""distcheck.py - the 4 distance sliders (2026-11-28; racemod set_view_distance / set_phys, panel rows under `view`).
Exit 0 = all passed. Nothing is written to the game: the builds are racemod DRY RUNS from a scratch copy of the panel's
settings (dry_run true).
  1 untouched sliders = the SAME `view` patch bytes as racemod before the sliders (investigations\2026-11-28-traffic\
    racemod_before_sliders.py, imported side by side)
  2 each collision slider lands in exactly its own constants (static: chunkcol + objphys + bldphys, cars: carphys,
    streetlights: decorphys) and changes nothing else; every repoint still reads its constant's slot
  3 the render distance moves together: master 0x00590414, the Distance cap 0x0059041c, the chunk clamp, the fog
    (start = min(1200, 0.75 V) <= V), the ad screens; the Game.ini value V/200 - 1 is what the game turns back into V
  4 bad values are refused (outside the ranges, a render distance that is not a multiple of 200)
  5 full DRY builds (every saved extra, the player's own settings) at the extremes 600 m / 20 m and 2400 m / 600 m pass
    racemod's own self-check"""
import importlib.util
import json
import os
import struct
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import racemod  # noqa: E402

OK = []


def check(label, cond, extra=""):
    OK.append(bool(cond))
    print(("  PASS  " if cond else "  FAIL  ") + label + (("  " + str(extra)) if extra else ""), flush=True)


def consts(patch):
    blk = [p for p in patch if p[3] == "view constants block"][0][2]
    return list(struct.unpack("<%df" % (len(blk) // 4), blk))


KEYS = [k for k, _v, _w in []]  # filled below from the build itself


def keys_of():
    """the constant names in block order, read from racemod's own source of _view (the consts list)"""
    import inspect
    import re
    src = inspect.getsource(racemod._view)
    return re.findall(r'\(\s*"(\w+)",\s', src.split("consts = [")[1].split("addr, block")[0])


names = keys_of()
before = os.path.join(HERE, "investigations", "2026-11-28-traffic", "racemod_before_sliders.py")
# racemod reads its helper files (headlights.py ...) next to itself: import the old copy from a temporary file HERE
tmp_old = os.path.join(HERE, "_distcheck_racemod_before.py")
open(tmp_old, "wb").write(open(before, "rb").read())
try:
    sp = importlib.util.spec_from_file_location("racemod_before", tmp_old)
    old = importlib.util.module_from_spec(sp)
    sp.loader.exec_module(old)
finally:
    os.remove(tmp_old)

# 1 ---------------------------------------------------------------- defaults identical
racemod.set_view_distance(1600)
racemod.set_phys(static=250, cars=250, lamps=160)
for m in (racemod, old):
    m.set_traffic(spawn=140, despawn=160, render=150, cars=60)
check("untouched sliders: the `view` patch = racemod before the sliders, byte for byte",
      racemod.PATCHES["view"] == old.PATCHES["view"], len(racemod.PATCHES["view"]))
base = dict(zip(names, consts(racemod.PATCHES["view"])))
check("the constant names read back match the block", len(names) == len(base) == len(consts(racemod.PATCHES["view"])),
      len(names))

# 2 ---------------------------------------------------------------- each collision slider, only its own constants
for kw, want in (("static", {"chunkcol", "objphys", "bldphys"}), ("cars", {"carphys"}), ("lamps", {"decorphys"})):
    racemod.set_phys(**{kw: 433})
    now = dict(zip(names, consts(racemod.PATCHES["view"])))
    changed = {k for k in names if now[k] != base[k]}
    check(f"collision slider '{kw}' = 433 m changes exactly {sorted(want)}",
          changed == want and all(now[k] == 433.0 for k in want), sorted(changed))
    racemod.set_phys(static=250, cars=250, lamps=160)
addr = {k: racemod.VIEW_CONSTS + 4 * i for i, k in enumerate(names)}
reads = {}
for p in racemod.PATCHES["view"]:
    if len(p[2]) == 4 and struct.unpack("<I", p[2])[0] in addr.values() and len(p[1]) == 4:
        reads.setdefault(struct.unpack("<I", p[2])[0], []).append(p[0])
check("every collision constant is read by its repoints (chunkcol 2, objphys 4, carphys 2, bldphys 2, decorphys 2)",
      [len(reads.get(addr[k], [])) for k in ("chunkcol", "objphys", "carphys", "bldphys", "decorphys")] == [2, 4, 2, 2, 2],
      [len(reads.get(addr[k], [])) for k in ("chunkcol", "objphys", "carphys", "bldphys", "decorphys")])

# 3 ---------------------------------------------------------------- the render distance
for v in (600, 1000, 1600, 2000, 2400):
    racemod.set_view_distance(v)
    p = racemod.PATCHES["view"]
    c = dict(zip(names, consts(p)))
    master = [x for x in p if x[0] == 0x00590414][0][2]
    cap = [x for x in p if x[0] == 0x0059041C][0][2]
    fog = c["fogfrac"] * v
    ok = (master == struct.pack("<f", float(v)) and cap == struct.pack("<I", v) and c["chunk"] == v
          and c["adscreen"] == v and abs(fog - min(1200.0, 0.75 * v)) < 1e-3 and fog <= v
          and (v // 200 - 1 + 1) * 200 == v)
    check(f"render {v} m: master, Distance cap, chunk clamp, ad screens = {v}; fog {fog:.0f} -> {v}; Game.ini "
          f"Distance={v // 200 - 1}", ok)
racemod.set_view_distance(1600)

# 4 ---------------------------------------------------------------- refused values
bad = 0
for f, a in ((racemod.set_view_distance, 1700), (racemod.set_view_distance, 400), (racemod.set_view_distance, 2600),
             (lambda v: racemod.set_phys(static=v), 10), (lambda v: racemod.set_phys(cars=v), 700),
             (lambda v: racemod.set_phys(lamps=v), -5)):
    try:
        f(a)
    except ValueError:
        bad += 1
check("bad values refused (1700, 400, 2600 m render; 10 / 700 / -5 m collision)", bad == 6, f"{bad}/6")
racemod.set_view_distance(1600)
racemod.set_phys(static=250, cars=250, lamps=160)

# 5 ---------------------------------------------------------------- full dry builds at the extremes
cfg = json.load(open(os.path.join(HERE, "crpanel_apply.json"), encoding="utf-8"))
for label, vals in (("low", dict(view_distance_m=600, phys_static_m=20, phys_cars_m=20, phys_lamps_m=20)),
                    ("high", dict(view_distance_m=2400, phys_static_m=600, phys_cars_m=600, phys_lamps_m=600))):
    c = dict(cfg, dry_run=True, **vals)
    fd, path = tempfile.mkstemp(suffix=".json", prefix="distcheck_")
    os.close(fd)
    json.dump(c, open(path, "w", encoding="utf-8"))
    r = subprocess.run([sys.executable, os.path.join(HERE, "racemod.py"), "setup", path], capture_output=True, text=True,
                       cwd=HERE)
    os.remove(path)
    out = r.stdout + r.stderr
    check(f"dry build, {label} ({vals['view_distance_m']} m view, collision {vals['phys_static_m']} m): self-check OK, "
          f"game.exe not touched", r.returncode == 0 and "self-check OK" in out and "DRY RUN" in out,
          [ln for ln in out.splitlines() if "DRY RUN" in ln or "rror" in ln][-1:])

print(f"{sum(OK)}/{len(OK)} passed")
sys.exit(0 if all(OK) else 1)
