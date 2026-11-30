"""drydiff.py - build the SAVED settings dry (RACEMOD_DRY_OUT keeps the bytes, game.exe untouched) and list every
byte range that differs from the installed game.exe, with the extra(s) whose patch covers it. 2026-11-22."""
import json
import os
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, ROOT)
import racemod  # noqa: E402

SCR = os.environ.get("TEMP", ROOT)
cfg = dict(racemod.load_state())
cfg["dry_run"] = True
cfg["race"] = "keep"
cj, out = os.path.join(SCR, "drydiff_saved.json"), os.path.join(SCR, "drydiff.exe")
json.dump(cfg, open(cj, "w"))
p = subprocess.run([sys.executable, "-W", "ignore", "racemod.py", "setup", cj], cwd=ROOT, capture_output=True,
                   text=True, env={**os.environ, "RACEMOD_DRY_OUT": out})
print([ln[:110] for ln in p.stdout.splitlines() if "DRY RUN" in ln] or p.stdout[-500:])
a, b = open(racemod.GAME, "rb").read(), open(out, "rb").read()
print("sizes", len(a), len(b))
runs, s = [], None
for i in range(min(len(a), len(b))):
    if a[i] != b[i] and s is None:
        s = i
    elif a[i] == b[i] and s is not None:
        runs.append([s, i])
        s = None
merged = []
for r in runs:
    if merged and r[0] - merged[-1][1] < 16:
        merged[-1][1] = r[1]
    else:
        merged.append(r)
cover = [(racemod.va2raw(a, va), len(new), n, va) for n, pl in racemod.PATCHES.items() for va, o, new, w in pl]
for s, e in merged:
    owners = sorted({f"{n} {va:#x}" for r0, ln, n, va in cover if r0 <= s < r0 + ln})
    print(f"  raw {s:#x}  {e - s:4d} bytes  {owners or 'NO PATCH COVERS IT'}")
os.remove(out)
