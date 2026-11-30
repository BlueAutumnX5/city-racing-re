"""dry_walkguard.py - build the player's SAVED settings DRY (RACEMOD_DRY_OUT keeps the bytes; game.exe untouched) and
list every byte range that differs from the installed game.exe with the extra whose patch covers it.
Expected = exactly the race walk guard: 7 bytes at 0x00432b92 (jmp) + the 25-byte cave at WG_CAVE, both keeplinks.
2026-11-26 (dry_recorder.py pattern)."""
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
cj, out = os.path.join(SCR, "dry_walkguard.json"), os.path.join(SCR, "dry_walkguard.exe")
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
site, cave = racemod.va2raw(a, 0x00432B92), racemod.va2raw(a, racemod.WG_CAVE)
inside = all((site <= s and e <= site + 7) or (cave <= s and e <= cave + len(racemod._wg)) for s, e in runs)
ok = (len(a) == len(b) and inside and b[site:site + 7] == racemod._s2jmp(0x00432B92, racemod.WG_CAVE, 7)
      and b[cave:cave + len(racemod._wg)] == racemod._wg)
print("ONLY the race walk guard differs:" if ok else "UNEXPECTED DIFFERENCES", ok)
import hashlib  # noqa: E402
print("dry exe sha256", hashlib.sha256(b).hexdigest()[:16], "| installed", hashlib.sha256(a).hexdigest()[:16])
os.remove(out)
os.remove(cj)
sys.exit(0 if ok else 1)
