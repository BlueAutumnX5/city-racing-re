r"""fpswatch.py - the newest debug-recorder log (Play logs), summarised: one line per N seconds of game time - fps (SEC
steps), cars stuck now (STUCK minus MOVED), police chases started / racers blamed so far, the race state (any racer in
state 3 = racing). READ-ONLY (reads a copy: the game keeps the file open).  USAGE  fpswatch.py [every_s=10] [from_s=0]"""
import glob
import os
import shutil
import sys
import tempfile

LOGS = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Play logs"
every = float(sys.argv[1]) if len(sys.argv) > 1 else 10.0
t_from = float(sys.argv[2]) if len(sys.argv) > 2 else 0.0
src = max(glob.glob(os.path.join(LOGS, "*.log")), key=os.path.getmtime)
tmp = tempfile.mktemp(suffix=".log")
shutil.copyfile(src, tmp)
stuck, chases, blames, racing, hitches = set(), 0, 0, set(), 0
last = -1e9
print(os.path.basename(src))
for line in open(tmp, encoding="utf-8", errors="replace"):
    p = line.split()
    if len(p) < 3:
        continue
    try:
        t = float(p[0])
    except ValueError:
        continue
    tag = p[1]
    if tag == "STUCK":
        stuck.add(p[2])
    elif tag == "MOVED":
        stuck.discard(p[2])
    elif tag == "POL" and p[2] == "chase":
        chases += 1
    elif tag == "POL" and p[2] == "blame":
        blames += 1
    elif tag == "STATE" and p[3] == "racer":
        (racing.add if p[-3 if p[-1].startswith("(") else -2].startswith("3/") or " 3/" in line.split("->")[1] else racing.discard)(p[2])
    elif tag == "SEC" and t >= t_from and t - last >= every:
        last = t
        print(f"{t:6.0f} s  fps {p[3]:>4}  stuck {len(stuck):3d}  racers racing {len(racing):2d}  "
              f"cop chases so far {chases:3d}  racers blamed {blames:2d}")
os.remove(tmp)
