r"""diff_builds.py (2026-11-19): every byte two dry builds differ in, by section, named against racemod's patch list.
USAGE  py diff_builds.py old.exe new.exe"""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402

a, b = open(sys.argv[1], "rb").read(), open(sys.argv[2], "rb").read()
print(f"sizes {len(a)} / {len(b)}")
secs = racemod.sections(b)
diff = []
for base, vsz, raw, rsz in secs:
    for k in range(rsz):
        if raw + k < len(a) and a[raw + k] != b[raw + k]:
            diff.append(base + k)
# runs
runs, s, prev = [], None, None
for v in diff:
    if s is None:
        s = prev = v
    elif v == prev + 1:
        prev = v
    else:
        runs.append((s, prev))
        s = prev = v
if s is not None:
    runs.append((s, prev))
sites = {}
for va, orig, new, what in racemod.PATCHES["tallland"]:
    sites[va] = (len(new), what)
print(f"{len(diff)} bytes differ in {len(runs)} runs")
for lo, hi in runs:
    owner = [f"{va:#x} {w}" for va, (n, w) in sites.items() if va <= lo and hi < va + n]
    print(f"  {lo:#010x}..{hi:#010x} ({hi - lo + 1} B): {racemod.read_at(a, lo, hi - lo + 1).hex()} -> "
          f"{racemod.read_at(b, lo, hi - lo + 1).hex()}   {owner[0] if owner else 'NOT A TALLLAND SITE'}")
