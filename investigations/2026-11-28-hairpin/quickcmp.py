r"""quickcmp.py - before/after health of the AI from hairwatch_*.jsonl: share of cars far off their route (|lat| > 10 m),
stopped (|v| < 2 km/h), and the inside-of-bend numbers, per role. Usage: quickcmp.py file1.jsonl [file2.jsonl ...]"""
import json
import sys


def pct(a, n):
    return 100.0 * a / n if n else 0.0


def q(xs, p):
    if not xs:
        return float("nan")
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(p * len(xs)))]


for fn in sys.argv[1:]:
    st = {}
    t0 = t1 = None
    for line in open(fn, encoding="utf-8"):
        try:
            d = json.loads(line)
        except ValueError:
            continue
        if "cars" not in d:
            continue
        t0 = d["t"] if t0 is None else t0
        t1 = d["t"]
        for c in d["cars"]:
            r = st.setdefault(c["role"], dict(n=0, far=0, stop=0, farstop=0, ins=[], ins_bend=[]))
            r["n"] += 1
            far = abs(c.get("lat", 0)) > 10
            stop = abs(c.get("v", 0)) < 2
            r["far"] += far
            r["stop"] += stop
            r["farstop"] += far and stop
            if not far and abs(c.get("v", 0)) > 15:
                r["ins"].append(c.get("inside", 0))
                if 45 <= abs(c.get("bend", 0)) <= 90:
                    r["ins_bend"].append(c.get("inside", 0))
    print(f"== {fn}  {t1 - t0 if t0 is not None else 0:.0f} s")
    for role, r in sorted(st.items()):
        print(f"  {role:8} samples {r['n']:7}  far>10m {pct(r['far'], r['n']):5.1f}%  stopped {pct(r['stop'], r['n']):5.1f}%"
              f"  far+stopped {pct(r['farstop'], r['n']):5.1f}%  | moving inside p50 {q(r['ins'], .5):5.2f} p99 {q(r['ins'], .99):5.2f}"
              f"  45-90deg bends p50 {q(r['ins_bend'], .5):5.2f} p99 {q(r['ins_bend'], .99):5.2f} max {max(r['ins_bend'] or [0]):5.2f}")
