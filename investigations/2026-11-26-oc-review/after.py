"""after.py - READ-ONLY: files changed after a cut time in one folder (full list, no cap). 2026-11-26.
Usage: after.py <root> <YYYY-MM-DD HH:MM>"""
import datetime
import os
import sys

root, cut = sys.argv[1], datetime.datetime.strptime(sys.argv[2], "%Y-%m-%d %H:%M").timestamp()
SKIP = {"target", "target-wip", "__pycache__", ".git"}
rows = []
for d, dirs, files in os.walk(root):
    dirs[:] = [x for x in dirs if x not in SKIP]
    for f in files:
        p = os.path.join(d, f)
        st = os.stat(p)
        if st.st_mtime >= cut:
            rows.append((st.st_mtime, st.st_size, os.path.relpath(p, root)))
print(f"{root}: {len(rows)} files after {sys.argv[2]}")
for t, s, r in sorted(rows):
    print(f"  {datetime.datetime.fromtimestamp(t):%m-%d %H:%M}  {s:>10}  {r}")
