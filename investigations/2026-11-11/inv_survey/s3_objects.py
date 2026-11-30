from collections import Counter
from objs import *

el, em = lists(ED)
fl_, fm = lists(ST)
print("parts with lists: factory", len(fl_), "editor", len(el))
tot_e = sum(len(v) for v in el.values()); tot_f = sum(len(v) for v in fl_.values())
print("objects: factory", tot_f, "editor", tot_e)
key = lambda o: (o[0], tuple(round(v, 2) for v in o[1]), tuple(round(v, 2) for v in o[2]))
added, removed = [], []
for part in sorted(set(el) | set(fl_)):
    a = Counter(key(o) for o in fl_.get(part, []))
    b = Counter(key(o) for o in el.get(part, []))
    for k, n in (b - a).items():
        added += [(part, k)] * n
    for k, n in (a - b).items():
        removed += [(part, k)] * n
print("added", len(added), "removed", len(removed))
for p, k in added:
    print("  +", p, k[0], k[1], "look", k[2])
for p, k in removed:
    print("  -", p, k[0], k[1], "look", k[2])
