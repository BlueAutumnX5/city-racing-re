r"""patch_checkall_tall.py (2026-11-19): checkall runs tallcheck.py (tall land + the land view box). ATOMIC edit."""
import os
import py_compile
import sys

PATH = r"D:\Projects Overflow\City Racing Work\checkall.py"
s = open(PATH, encoding="utf-8").read()
if "tallcheck.py" in s:
    sys.exit("already there")
a = '''    ("rocks + trees as objects are drawn (natureobj)", ["naturecheck.py"], False),'''
assert s.count(a) == 1
s = s.replace(a, a + '''
    ("tall land: collision, heights, view box (tallland)", ["tallcheck.py"], True),''')
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, PATH)
print("checkall.py patched")
