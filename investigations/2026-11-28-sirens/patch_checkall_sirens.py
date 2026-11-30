r"""patch_checkall_sirens.py - 2026-11-28: the sirens' two checks join checkall: sirendoorcheck.py (the door on the real
exe bytes, quick) and sirentestcheck.py (the real DLL on real DirectSound, quick: ~9 s). Atomic: backup once -> temp ->
py_compile -> child test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-sirens")
SRC = os.path.join(ROOT, "checkall.py")
OLD = '''    ("Real-Time tab: Repair my car = the game's own Workshop repair (realtimecheck)", ["realtimecheck.py"], False),
'''
NEW = OLD + '''    ("police sirens one per car: the door on the real exe (sirens)", ["sirendoorcheck.py"], False),
    ("police sirens one per car: the DLL on real DirectSound (sirens)", ["sirentestcheck.py"], False),
'''


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "sirendoorcheck" not in s, "already patched"
    assert s.count(OLD) == 1
    bak = os.path.join(INV, "checkall_before_sirens.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    s = s.replace(OLD, NEW)
    tmp = SRC + ".sirens.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);print('entries', sum(1 for c in m.CHECKS if 'siren' in c[1][0]))"
                        % (ROOT, tmp)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - checkall.py untouched")
    os.replace(tmp, SRC)
    print("checkall.py patched; backup", bak)


if __name__ == "__main__":
    main()
