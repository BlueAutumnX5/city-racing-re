r"""patch_checkall_fastrays.py - add fastrayscheck.py to checkall.py (2026-11-15), ATOMICALLY (temp, compile, os.replace)."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "checkall.py")
s = open(P, encoding="utf-8").read()
if "fastrayscheck.py" in s:
    sys.exit("already applied")
old = '''    ("smart racers door (smartracers)", ["smartracerscheck.py"], False),
'''
assert s.count(old) == 1
s = s.replace(old, old + '''    ("faster rays: door + grid, identical answers (fastrays)", ["fastrayscheck.py"], False),
''')
tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("checkall.py: fastrayscheck added")
