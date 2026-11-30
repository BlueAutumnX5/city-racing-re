"""Which bytes of .crhl / .crmod / .text slack do racemod's PATCHES write (all patches, every extra)."""
import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod as R

iv = []
for name, lst in R.PATCHES.items():
    for va, orig, new, why in lst:
        iv.append((va, va + len(new), name, why[:50]))
iv.sort()


def show(lo, hi, label):
    print(f"=== {label} {lo:#x}..{hi:#x}")
    prev = lo
    for a, b, n, w in iv:
        if b <= lo or a >= hi:
            continue
        if a > prev:
            print(f"   FREE {prev:#x}..{a:#x} ({a - prev} bytes)  [+{prev - lo:#x}..+{a - lo:#x}]")
        print(f"   {a:#x}..{b:#x} +{a - lo:#x} {n}: {w}")
        prev = max(prev, b)
    if prev < hi:
        print(f"   FREE {prev:#x}..{hi:#x} ({hi - prev} bytes)")


show(R.HL_VA + 0x1C000, R.HL_VA + 0x20000, ".crhl tail")
show(0x0056722b, 0x00567400, ".text slack")
