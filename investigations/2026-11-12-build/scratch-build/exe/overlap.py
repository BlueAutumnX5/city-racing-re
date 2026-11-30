import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod

NEW = ("tallland", "linkpath", "objup")
spans = {}
for n, edits in racemod.PATCHES.items():
    for va, orig, new, why in edits:
        spans.setdefault(n, []).append((va, va + len(new)))
hits = []
for a in NEW:
    for va0, va1 in spans[a]:
        for b, lst in spans.items():
            if b == a:
                continue
            for vb0, vb1 in lst:
                if va0 < vb1 and vb0 < va1:
                    hits.append((a, hex(va0), b, hex(vb0), hex(vb1)))
print("overlaps:", hits if hits else "none")
# who else touches the A* / nearest / loader / heightfield / GetExactAltitude functions
ranges = [(0x0042d260, 0x0042db00, "A* + nearest"), (0x00429470, 0x004297d0, "StaticObjects loader"),
          (0x00430850, 0x00430a00, "heightfield setup"), (0x0042b9c0, 0x0042bd20, "GetExactAltitude")]
for lo, hi, lab in ranges:
    who = sorted({(n, hex(va)) for n, lst in spans.items() for va, ve in lst if va < hi and lo < ve})
    print(lab, who)
