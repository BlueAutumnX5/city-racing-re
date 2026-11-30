"""rep.py FILE PAIRS.py : apply exact (old, new) replacements, line-ending agnostic; writes back with the file's original ending.
Each old string must occur exactly once."""
import sys
path, pairs_file = sys.argv[1], sys.argv[2]
raw = open(path, "rb").read().decode("utf-8")
crlf = raw.count("\r\n") > raw.count("\n") // 2
s = raw.replace("\r\n", "\n")
ns = {}
exec(open(pairs_file, encoding="utf-8").read(), ns)
ok = True
for i, (old, new) in enumerate(ns["PAIRS"]):
    old = old.replace("\r\n", "\n")
    new = new.replace("\r\n", "\n")
    n = s.count(old)
    if n != 1:
        print(f"pair {i}: found {n} times, NOT applied: {old[:80]!r}")
        ok = False
        continue
    s = s.replace(old, new)
    print(f"pair {i}: ok")
if crlf:
    s = s.replace("\n", "\r\n")
open(path, "wb").write(s.encode("utf-8"))
print("crlf" if crlf else "lf", "written", "ALL OK" if ok else "SOME FAILED")
