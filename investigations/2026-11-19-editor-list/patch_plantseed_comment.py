r"""patch_plantseed_comment.py (2026-11-20): racemod.py plantseed comment states the MEASURED reason for the mix. Atomic."""
import os
import py_compile

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(PATH, encoding="utf-8").read()
a = '''# cell's own place-map index (the very number the loop just read: ((zz * 600 + xx) * 30 + row * 600 + column), mixed so
# neighbouring cells do not start alike: the C runtime's LCG gives near-equal first numbers for seeds 1, 2, 3): a tree's or
# rock's look depends on its own cell only.'''
b = '''# cell's own place-map index (the very number the loop just read: ((zz * 600 + xx) * 30 + row * 600 + column), mixed: the
# C runtime's LCG moves its first number only ~3.3 per seed step, so on the player's map same-row trees 2 cells apart would
# share a model 47 % of the time and 4 apart never - a stripe pattern; mixed both are ~33 %, plantseedcheck.py F): a
# tree's or rock's look depends on its own cell only.'''
assert s.count(a) == 1
s = s.replace(a, b)
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, PATH)
print("racemod.py comment updated")
