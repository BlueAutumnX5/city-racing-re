"""install_block.py - put the racerchase extra into racemod.py ATOMICALLY: backup, temp copy edited, py_compile, a
child process test-IMPORTS the temp (SourceFileLoader + exec_module: the 11-20 lesson) and checks the extra builds,
only then os.replace. 2026-11-22."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
RM = os.path.join(ROOT, "racemod.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(RM, encoding="utf-8").read()
if "def _racerchase(" in src:
    sys.exit("racerchase is already in racemod.py")
shutil.copy2(RM, os.path.join(HERE, "racemod_before_racerchase.py"))
block = open(os.path.join(HERE, "racerchase_block.py"), encoding="utf-8").read()

anchor = 'set_racer_mode(_saved("racer_mode", RACER_MODE_DEFAULT))\n'
assert src.count(anchor) == 1, "anchor"
src = src.replace(anchor, anchor + block, 1)

old = '"smarttraffic", "smartracers", "fastrays",'
assert src.count(old) == 1, "EXTRAS anchor"
src = src.replace(old, '"smarttraffic", "smartracers", "racerchase", "fastrays",', 1)

old = '"smartracers": ["drivetrain", "hlsect"],'
assert src.count(old) == 1, "REQUIRES anchor"
src = src.replace(old, old + ' "racerchase": ["drivetrain", "hlsect"],', 1)

old = '''    "smartracers": ("racer_mode", lambda v: set_racer_mode(v), lambda: RACER_MODE, "mode", RACER_MODE_RANGE,
                    RACER_MODE_DEFAULT),
'''
assert src.count(old) == 1, "VALUED anchor"
src = src.replace(old, old + '''    "racerchase": ("chase_mask", lambda v: set_chase_mask(v), lambda: CHASE_MASK, "mask", CHASE_MASK_RANGE,
                   CHASE_MASK_DEFAULT),
''', 1)

tmp = RM + ".tmp_racerchase.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("racemod_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("racemod_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
assert "racerchase" in m.EXTRAS and "racerchase" in m.VALUED and m.REQUIRES["racerchase"] == ["drivetrain", "hlsect"]
pl = m.PATCHES["racerchase"]
assert len(pl) == 13, len(pl)
print("child import OK:", len(pl), "patches, cave", hex(pl[0][0]), len(pl[0][2]), "bytes, mask", m.CHASE_MASK)
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp racemod does NOT import - racemod.py left untouched")
os.replace(tmp, RM)
print("racemod.py updated (backup: racemod_before_racerchase.py)")
