"""read-only: do the installed RE game.exe's tallland / linkpath / objup bytes equal what racemod.py builds NOW?"""
import hashlib
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod

INST = r"C:\Program Files (x86)\GameTop.com\City Racing RE\game.exe"
exes = {"installed": open(INST, "rb").read()}
for a in sys.argv[1:]:
    exes[a.rsplit("\\", 1)[-1]] = open(a, "rb").read()
for label, exe in exes.items():
    print(f"{label}: {len(exe):,} bytes sha256 {hashlib.sha256(exe).hexdigest()[:16].upper()}")
    secs = racemod.sections(exe)

    def off(va):
        for b, v, r, rs in secs:
            if b <= va < b + max(v, rs):
                return r + (va - b)
        return None

    for name in ("keeplinks", "tallland", "linkpath", "objup"):
        same = orig = other = nbytes = 0
        for va, o, new, why in racemod.PATCHES[name]:
            f = off(va)
            got = exe[f:f + len(new)] if f is not None else b""
            nbytes += len(new)
            if got == new:
                same += 1
            elif got == o:
                orig += 1
            else:
                other += 1
                print(f"    {name} {va:#010x}: neither factory nor current patch  ({why[:60]})")
        n = len(racemod.PATCHES[name])
        state = "ALL = current racemod bytes" if same == n else "NOT installed (all factory bytes)" if orig == n else "MIXED"
        print(f"  {name:10s} {n:2d} edits, {nbytes:5d} bytes: {same} current, {orig} factory, {other} other -> {state}")
