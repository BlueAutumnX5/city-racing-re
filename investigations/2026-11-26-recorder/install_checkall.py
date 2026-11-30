"""install_checkall.py - register recordercheck.py in checkall.py ATOMICALLY (backup, temp, py_compile, child
test-import, os.replace) and in the WIP DLL suite (run_dll_checks_wip.py, a tool: plain edit). 2026-11-26."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
HERE = os.path.dirname(os.path.abspath(__file__))
CA = os.path.join(ROOT, "checkall.py")
src = open(CA, encoding="utf-8").read()
assert "recordercheck.py" not in src, "already registered"
anchor = '    ("police chase racers: the doors + the GO (racerchase)", ["policecheck.py"], False),\n'
assert src.count(anchor) == 1
src = src.replace(anchor, anchor + '    ("debug recorder on real Windows: the log, F9, EXIT, off = no file (recorder)", ["recordercheck.py"], False),\n', 1)
shutil.copy2(CA, os.path.join(HERE, "checkall_before_recorder.py"))
tmp = CA + ".tmp_recorder.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("checkall_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("checkall_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
names = [s for g in vars(m).values() if isinstance(g, (list, tuple)) for e in g if isinstance(e, tuple) and len(e) == 3
         for s in (e[1] if isinstance(e[1], list) else [])]
assert "recordercheck.py" in names and "policecheck.py" in names, names[-5:]
print("child import OK:", len(names), "check scripts listed, recordercheck.py among them")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True, cwd=ROOT)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp checkall does NOT import - checkall.py left untouched")
os.replace(tmp, CA)
print("checkall.py updated (backup: checkall_before_recorder.py)")

W = os.path.join(ROOT, r"investigations\2026-11-22-audio\run_dll_checks_wip.py")
w = open(W, encoding="utf-8").read()
old = '"watercheck.py", "blinkcheck.py", "policecheck.py"]'
if "recordercheck.py" not in w:
    assert w.count(old) == 1
    shutil.copy2(W, os.path.join(HERE, "run_dll_checks_wip_before_recorder.py"))
    open(W, "w", encoding="utf-8").write(w.replace(old, '"watercheck.py", "blinkcheck.py", "policecheck.py",\n          "recordercheck.py"]'))
    py_compile.compile(W, doraise=True)
    print("run_dll_checks_wip.py: recordercheck.py added")
