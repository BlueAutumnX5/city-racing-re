"""recent.py - READ-ONLY: list files changed after my last session (2026-11-22 14:00) in the OC folders and in the
originals they came from, plus folder sizes/file counts. 2026-11-26."""
import datetime
import os

CUT = datetime.datetime(2026, 11, 22, 14, 0).timestamp()
ROOTS = [r"D:\Projects Overflow\City Racing Work OC", r"D:\Projects Overflow\City Racing RE OC",
         r"D:\Projects Overflow\City Racing Editor OC", r"D:\Projects Overflow\City Racing RE backups OC",
         r"D:\Projects Overflow\City Racing Work", r"D:\Projects Overflow\City Racing Editor",
         r"D:\Projects Overflow\_Backups", r"C:\Program Files (x86)\GameTop.com\City Racing RE"]
SKIP = {"target", "target-wip", "__pycache__", ".git"}
for root in ROOTS:
    n = size = 0
    recent = []
    for d, dirs, files in os.walk(root):
        dirs[:] = [x for x in dirs if x not in SKIP]
        for f in files:
            p = os.path.join(d, f)
            try:
                st = os.stat(p)
            except OSError:
                continue
            n += 1
            size += st.st_size
            if st.st_mtime >= CUT:
                recent.append((st.st_mtime, st.st_size, os.path.relpath(p, root)))
    print(f"\n=== {root}\n    {n} files, {size / 1e6:.0f} MB, {len(recent)} changed since 11-22 14:00")
    for t, s, r in sorted(recent)[:80]:
        print(f"    {datetime.datetime.fromtimestamp(t):%m-%d %H:%M}  {s:>10}  {r}")
    if len(recent) > 80:
        print(f"    ... {len(recent) - 80} more")
