r"""patch_drivelog_table.py - reserve the drive-log table TD_TABLE in racemod.py (2026-11-16), ATOMICALLY."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "racemod.py")
s = open(P, encoding="utf-8").read()
if "TD_TABLE" in s:
    sys.exit("already applied")
old = '''FR_CALL_SITE = 0x00538489                        # castRay: call 0x0051e8f0'''
assert s.count(old) == 1
s = s.replace(old, '''# the DRIVE LOG table (crdrive lib.rs td_write; re-tools/drivelog.py reads it): every smart traffic car / racer
# writes its current decision here, 32 bytes per slot of crdrive's 256 (2026-11-16, the player's idea)
TD_TABLE = HL_VA + 0x153600
TD_SLOTS, TD_ENTRY = 256, 32
assert TD_TABLE >= FR_STATS + 128 and TD_TABLE + TD_SLOTS * TD_ENTRY <= HL_VA + HL_VSIZE
''' + old)
tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("racemod.py: TD_TABLE reserved")
