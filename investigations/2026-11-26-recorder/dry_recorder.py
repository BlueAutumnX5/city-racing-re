"""dry_recorder.py - build the SAVED settings + `recorder` DRY (RACEMOD_DRY_OUT keeps the bytes; game.exe untouched)
and list every byte range that differs from the installed game.exe with the extra whose patch covers it: expected =
exactly the 4 bytes at DT_SETTINGS+128 (the recorder's on). 2026-11-26 (drydiff.py pattern)."""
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
cfg["extras"] = list(cfg.get("extras", [])) + ["recorder"]
cj, out = os.path.join(SCR, "dry_recorder.json"), os.path.join(SCR, "dry_recorder.exe")
json.dump(cfg, open(cj, "w"))
p = subprocess.run([sys.executable, "-W", "ignore", "racemod.py", "setup", cj], cwd=ROOT, capture_output=True,
                   text=True, env={**os.environ, "RACEMOD_DRY_OUT": out})
print([ln[:110] for ln in p.stdout.splitlines() if "DRY RUN" in ln] or p.stdout[-800:])
a, b = open(racemod.GAME, "rb").read(), open(out, "rb").read()
print("sizes", len(a), len(b))
runs, s = [], None
for i in range(min(len(a), len(b))):
    if a[i] != b[i] and s is None:
        s = i
    elif a[i] == b[i] and s is not None:
        runs.append((s, i))
        s = None
cover = [(racemod.va2raw(a, va), len(new), n, va) for n, pl in racemod.PATCHES.items() for va, o, new, w in pl]
for s, e in runs:
    owners = sorted({f"{n} {va:#x}" for r0, ln, n, va in cover if r0 <= s < r0 + ln})
    print(f"  raw {s:#x}  {e - s} bytes  {owners or 'NO PATCH COVERS IT'}")
rec = racemod.va2raw(a, racemod.DT_SETTINGS + 128)
ok = len(a) == len(b) and len(runs) == 1 and runs[0][0] == rec and b[rec:rec + 4] == b"\x01\0\0\0"
print("ONLY the recorder's on-flag differs:" if ok else "UNEXPECTED DIFFERENCES", ok)
os.remove(out)
os.remove(cj)
sys.exit(0 if ok else 1)
