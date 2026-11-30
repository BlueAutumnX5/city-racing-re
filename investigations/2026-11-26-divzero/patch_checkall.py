r"""patch_checkall.py - add walkguardcheck.py after the reset guard entry. Atomic (temp, py_compile, child import, replace)."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
SRC = os.path.join(ROOT, "checkall.py")
BAK = os.path.join(ROOT, "investigations", "2026-11-26-divzero", "checkall_before_walkguard.py")
s = open(SRC, encoding="utf-8").read()
assert "walkguardcheck" not in s
A = '    ("reset next to a box with no links (keeplinks)", ["resetguardcheck.py"], False),\n'
assert s.count(A) == 1
s = s.replace(A, A + '    ("race course start next to a box with no links (keeplinks)", ["walkguardcheck.py"], False),\n')
if not os.path.exists(BAK):
    shutil.copy2(SRC, BAK)
tmp = SRC + ".walkguard.tmp.py"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
r = subprocess.run([sys.executable, "-c", "import importlib.util;sp=importlib.util.spec_from_file_location('ca',r'%s');"
                    "m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m);print('import ok')" % tmp],
                   capture_output=True, text=True, cwd=ROOT)
print(r.stdout, r.stderr[-1500:])
if "import ok" not in r.stdout:
    os.remove(tmp)
    raise SystemExit("child import FAILED - checkall.py untouched")
os.replace(tmp, SRC)
print("checkall.py patched; backup", BAK)
