"""register tailcheck.py in checkall.py ATOMICALLY (temp, py_compile, child load of CHECKS, os.replace)."""
import os, py_compile, shutil, subprocess, sys
ROOT = r"D:\Projects Overflow\City Racing Work"
CA = os.path.join(ROOT, "checkall.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(CA, encoding="utf-8").read()
if "tailcheck.py" in src:
    sys.exit("already registered")
shutil.copy2(CA, os.path.join(HERE, "checkall_before_tail.py"))
old = '''    ("police chase racers: the doors + the GO (racerchase)", ["policecheck.py"], False),
'''
assert src.count(old) == 1
src = src.replace(old, '''    ("zero-tail memory: no two extras overlap (tailcheck)", ["tailcheck.py"], False),
''' + old, 1)
tmp = CA + ".tmp_tail.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
src = open({tmp!r}, encoding="utf-8").read()
ns = {{"__name__": "checkall_tmp", "__file__": {tmp!r}}}
exec(compile(src.split("if __name__")[0], {tmp!r}, "exec"), ns)
labels = [c[1][0] for c in ns["CHECKS"]]
assert "tailcheck.py" in labels and "policecheck.py" in labels, labels
print("child load OK:", len(labels), "checks")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True, cwd=ROOT)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp checkall does NOT load - checkall.py left untouched")
os.replace(tmp, CA)
print("checkall.py updated (backup: checkall_before_tail.py)")
