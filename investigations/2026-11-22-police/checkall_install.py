"""checkall_install.py - register policecheck.py (the racerchase doors in the emulator) and policepanelcheck.py (the
Police chase boxes + dry builds) in checkall.py ATOMICALLY (temp, py_compile, child test-import, os.replace)."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
CA = os.path.join(ROOT, "checkall.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(CA, encoding="utf-8").read()
if "policecheck.py" in src:
    sys.exit("already registered")
shutil.copy2(CA, os.path.join(HERE, "checkall_before_police.py"))
old = '''    ("smart racers door (smartracers)", ["smartracerscheck.py"], False),
'''
assert src.count(old) == 1
src = src.replace(old, old + '''    ("police chase racers: the doors + the GO (racerchase)", ["policecheck.py"], False),
''', 1)
old = '''    ("Racer driving buttons + dry builds (smartracers)", ["racerpanelcheck.py"], True),
'''
assert src.count(old) == 1
src = src.replace(old, old + '''    ("Police chase boxes + dry builds (racerchase)", ["policepanelcheck.py"], True),
''', 1)
tmp = CA + ".tmp_police.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.argv = ["checkall.py"]
loader = importlib.machinery.SourceFileLoader("checkall_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("checkall_tmp", loader)
m = importlib.util.module_from_spec(spec)
src = open({tmp!r}, encoding="utf-8").read()
head = src.split("\\nprint(")[0] if "def main" not in src else src
code = compile(src.split("if __name__")[0], {tmp!r}, "exec")
ns = {{"__name__": "checkall_tmp", "__file__": {tmp!r}}}
exec(code, ns)
labels = [c[1][0] for c in ns["CHECKS"]]
assert "policecheck.py" in labels and "policepanelcheck.py" in labels, labels
print("child import OK:", len(labels), "checks")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True, cwd=ROOT)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp checkall does NOT load - checkall.py left untouched")
os.replace(tmp, CA)
print("checkall.py updated (backup: checkall_before_police.py)")
