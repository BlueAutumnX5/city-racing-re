r"""fpsstuck.py - 2026-11-29 01:08 session went 141 -> 5 fps in 4 minutes. From the debug recorder's log (a COPY: the game
keeps the file open): every 15 s - fps (SEC steps), cars currently STUCK (STUCK minus MOVED), how many of those are within
150 m of you, cars in the snapshot within 250 m, and your position. READ-ONLY.  USAGE  fpsstuck.py log"""
import math
import shutil
import sys
import tempfile

src = sys.argv[1]
tmp = tempfile.mktemp(suffix=".log")
shutil.copyfile(src, tmp)
stuck = {}          # id -> (x, z)
you = (0.0, 0.0)
near_snap = 0
last_t = -99
cur_snap_t, cur_snap = None, 0
print("   time   fps  stuck  stuck<150m  cars<250m  you at")
for line in open(tmp, encoding="utf-8", errors="replace"):
    p = line.split()
    if len(p) < 2:
        continue
    try:
        t = float(p[0])
    except ValueError:
        continue
    tag = p[1]
    if tag == "YOU" and "at" in p:
        i = p.index("at")
        xyz = p[i + 1].split(",")
        try:
            x, z = float(xyz[0]), float(xyz[2])
            if not math.isnan(x):
                you = (x, z)
        except (ValueError, IndexError):
            pass
    elif tag == "STUCK":
        i = p.index("at")
        xyz = p[i + 1].split(",")
        stuck[p[2]] = (float(xyz[0]), float(xyz[2]))
    elif tag == "MOVED":
        stuck.pop(p[2], None)
    elif tag == "CAR":
        if cur_snap_t != t:
            cur_snap_t, cur_snap = t, 0
        cur_snap += 1
    elif tag == "SEC" and t - last_t >= 15:
        last_t = t
        steps = p[3]
        near = sum(1 for (x, z) in stuck.values() if math.hypot(x - you[0], z - you[1]) < 150)
        print(f"{t:7.0f} {steps:>5} {len(stuck):6d} {near:11d} {cur_snap:10d}  {you[0]:.0f},{you[1]:.0f}")
