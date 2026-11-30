import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
items = [(va, va + len(new), n) for n, e in racemod.PATCHES.items() for va, o, new, w in e if va >= racemod.HL_VA and va < racemod.HL_VA + 0x30000]
items.sort()
for i in range(len(items)):
    for j in range(i + 1, len(items)):
        a, b = items[i], items[j]
        if b[0] >= a[1]:
            break
        if a[2] != b[2]:
            print("overlap", a[2], hex(a[0]), hex(a[1]), b[2], hex(b[0]), hex(b[1]))
print("done", len(items))
