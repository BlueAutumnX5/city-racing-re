"""freegaps.py - READ-ONLY: every byte range ANY racemod extra writes inside the .crhl section's file-backed part
(HL_VA .. HL_VA + HL_RSIZE), merged, and the free gaps between them (>= 0x80 bytes). For placing new caves without
touching another extra's bytes. 2026-11-22 (police chase racers). Imports racemod (read only; nothing is written)."""
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402

lo, hi = racemod.HL_VA, racemod.HL_VA + racemod.HL_RSIZE
used = []
for name, plist in racemod.PATCHES.items():
    for p in plist:
        addr, new = p[0], p[2]
        if lo <= addr < hi:
            used.append((addr, addr + len(new), name))
used.sort()
merged = []
for a, b, n in used:
    if merged and a <= merged[-1][1]:
        merged[-1][1] = max(merged[-1][1], b)
        merged[-1][2].add(n)
    else:
        merged.append([a, b, {n}])
print(f".crhl file part {lo:#x}..{hi:#x}; {len(used)} patch ranges from {len(racemod.PATCHES)} extras")
prev = lo
for a, b, names in merged:
    if a - prev >= 0x80:
        print(f"  FREE  +{prev - lo:#08x} .. +{a - lo:#08x}  ({a - prev:6d} bytes)")
    prev = max(prev, b)
if hi - prev >= 0x80:
    print(f"  FREE  +{prev - lo:#08x} .. +{hi - lo:#08x}  ({hi - prev:6d} bytes)")
