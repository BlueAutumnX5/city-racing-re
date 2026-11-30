"""diff_trail.py - the dry build (argv[1]) vs the installed RE game.exe: every differing byte must be a smoke spot."""
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod as r  # noqa: E402

a = open(r"C:\Program Files (x86)\GameTop.com\City Racing RE\game.exe", "rb").read()
b = open(sys.argv[1], "rb").read()
assert len(a) == len(b)
secs = r.sections(b)


def va(o):
    for base, v, ro, rs in secs:
        if ro <= o < ro + rs:
            return base + o - ro
    return None


diff = [va(i) for i in range(len(a)) if a[i] != b[i]]
ranges = []
for v in diff:
    if ranges and v is not None and ranges[-1][1] is not None and v - ranges[-1][1] <= 4:
        ranges[-1][1] = v
    else:
        ranges.append([v, v])
allowed = {
    "site 0x434a31 (jump target)": (0x434A31, 0x434A41),
    "site 0x434b0e (new)": (0x434B0E, 0x434B17),
    "ES3 caves + data (new)": (r.ES3_EVERY, r.ES3_DATA + 20),
    "alpha cave (new darkness rule)": (r.ES_ALPHA, r.ES2_DATA),
    "ES2 data (darkness A, B)": (r.ES2_DATA, r.ES2_DATA + 24),
    "the 11-13 interval cave (now empty)": (r.ES_EVERY, r.ES_EVERY + 0x20),
}
bad = 0
for lo, hi in ranges:
    who = [k for k, (x, y) in allowed.items() if lo is not None and x <= lo and hi < y]
    bad += not who
    print(f"{lo:#x}..{hi:#x} ({hi - lo + 1} B): {who[0] if who else 'NOT A SMOKE SPOT'}")
print(f"{len(diff)} bytes differ in {len(ranges)} ranges; {'ALL smoke spots' if not bad else str(bad) + ' OUTSIDE'}")
