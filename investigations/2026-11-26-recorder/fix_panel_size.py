"""fix_panel_size.py - the recorder's panel text said 1-2 MB per hour; the real rate is ~10-20 MB (up to 48 near cars a
second at ~115 bytes each). Atomic: temp, py_compile, child import, os.replace. 2026-11-26."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
CP = os.path.join(ROOT, "crpanel.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(CP, encoding="utf-8").read()
old = '"The files stay on your PC (about 1-2 MB per hour). Nothing shows on screen. Turn it off when you do "\n                 "not need it."'
new = ('"The files stay on your PC: about 10-20 MB per hour of play (the game\'s drive, C:) - delete old ones "\n'
       '                 "any time. Nothing shows on screen. Turn it off when you do not need it."')
assert src.count(old) == 1, "old text"
src = src.replace(old, new, 1)
shutil.copy2(CP, os.path.join(HERE, "crpanel_before_sizefix.py"))
tmp = CP + ".tmp_sizefix.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("crpanel_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("crpanel_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
assert "10-20 MB per hour" in m.EXTRA["recorder"][2]
print("child import OK")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True)
print(r.stdout.strip(), r.stderr.strip()[-600:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("crpanel.py left untouched")
os.replace(tmp, CP)
print("crpanel.py: size text fixed")
