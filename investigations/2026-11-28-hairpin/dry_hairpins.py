"""dry_hairpins.py - build the player's SAVED settings DRY (RACEMOD_DRY_OUT keeps the bytes; game.exe untouched) and
list every byte range that differs from the installed game.exe with the extra whose patch covers it.
Expected: ONLY hairpins (the racer door 0x0043f181, the traffic door 0x0043c762, the cave .crhl +0x1B840).
2026-11-28 (dry_rechud.py pattern)."""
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
cfg["extras"] = list(cfg.get("extras", [])) + ["hairpins"]
cj, out = os.path.join(SCR, "dry_hairpins.json"), os.path.join(SCR, "dry_hairpins.exe")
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
print("hairpins in build:", "hairpins" in cfg["extras"])
os.remove(out)
os.remove(cj)
