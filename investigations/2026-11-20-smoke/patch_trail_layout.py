r"""patch_trail_layout.py (2026-11-20): the interval cave is 117 bytes - give it 0x80 (ES3 caves re-laid). Atomic."""
import os
import py_compile
import subprocess
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(PATH, encoding="utf-8").read()
a = '''ES3_EVERY = HL_VA + 0x1D700                      # .. +0x1D760 (free: after plantseed's cave, before HK_CAVE)
ES3_SIZE = HL_VA + 0x1D760                       # .. +0x1D7A0
ES3_DATA = HL_VA + 0x1D7A0                       # 2 x spacing, shortest interval, v^2 floor, touch / 2, widest (.. +0x1D7B4)'''
b = '''ES3_EVERY = HL_VA + 0x1D700                      # .. +0x1D780 (117 bytes; free: after plantseed's cave, before HK_CAVE)
ES3_SIZE = HL_VA + 0x1D780                       # .. +0x1D7D0 (74 bytes)
ES3_DATA = HL_VA + 0x1D7D0                       # 2 x spacing, shortest interval, v^2 floor, touch / 2, widest (.. +0x1D7E4)'''
assert s.count(a) == 1
s = s.replace(a, b)
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
# the module must IMPORT (the panel imports it): try the temp copy in a child before it replaces racemod.py
chk = subprocess.run([sys.executable, "-c", "import importlib.util as u, importlib.machinery as mc, sys; "
                      "sys.path.insert(0, r'D:\\Projects Overflow\\City Racing Work'); "
                      "ld = mc.SourceFileLoader('racemod_try', r'" + tmp + "'); sp = u.spec_from_loader('racemod_try', ld); "
                      "m = u.module_from_spec(sp); ld.exec_module(m); print('imports OK', len(m.PATCHES['linger']))"],
                     capture_output=True, text=True)
print(chk.stdout.strip(), chk.stderr.strip()[-800:])
assert chk.returncode == 0 and "imports OK" in chk.stdout
os.replace(tmp, PATH)
print("racemod.py re-laid")
