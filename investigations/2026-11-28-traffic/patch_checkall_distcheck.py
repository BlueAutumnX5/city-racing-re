r"""patch_checkall_distcheck.py - 2026-11-28: distcheck.py (the 4 distance sliders) joins checkall as a SLOW check (two
full dry builds). Atomic: backup once -> temp -> py_compile -> child test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "checkall.py")
OLD = '''    ("Real-Time tab: Repair my car = the game's own Workshop repair (realtimecheck)", ["realtimecheck.py"], False),
'''
NEW = OLD + '''    ("the 4 distance sliders: render + collision, dry builds at the extremes (distcheck)", ["distcheck.py"], True),
'''


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "distcheck" not in s, "already patched"
    assert s.count(OLD) == 1
    bak = os.path.join(INV, "checkall_before_distcheck.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    s = s.replace(OLD, NEW)
    tmp = SRC + ".distcheck.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);print('entries', [c[2] for c in m.CHECKS if 'distcheck' in c[1][0]])"
                        % (ROOT, tmp)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - checkall.py untouched")
    os.replace(tmp, SRC)
    print("checkall.py patched; backup", bak)


if __name__ == "__main__":
    main()
