r"""playlog.py - read a DEBUG RECORDER log (racemod `recorder`, crdrive recorder.rs; 2026-11-26). READ-ONLY.

usage: playlog.py [log | latest | list] [--mark N] [--window S] [--tag TAG] [--from T] [--to T] [--dir DIR]
  latest (default)   the newest log in <game>\Play logs: the summary + every F9 mark with +-S s (default 30) around it
  list               every log: start, length, clean exit or CRASH, marks
  --mark N           only mark N's window; --window S its size (s)
  --tag TAG          only these lines (POL, AI, STATE, STUCK, MOVED, YOU, CAR, SEC, HITCH, GAP, MARK, ...)
  --from / --to T    only lines between these session times (s)
Line format: `<seconds> <TAG> ...` (see recorder.rs)."""
import argparse
import collections
import glob
import os
import re
import sys

GAME = r"C:\Program Files (x86)\GameTop.com\City Racing RE"


def load(path):
    rows = []
    for ln in open(path, encoding="ascii", errors="replace"):
        ln = ln.rstrip("\n")
        m = re.match(r"(\d+\.\d+) (\S+) ?(.*)", ln)
        if m:
            rows.append((float(m.group(1)), m.group(2), m.group(3)))
    return rows


def clock(t):
    m, s = divmod(t, 60)
    return f"{int(m):3d}:{s:06.3f}"


def summary(path, rows):
    tags = collections.Counter(r[1] for r in rows)
    end = rows[-1][0] if rows else 0.0
    clean = bool(rows) and rows[-1][1] == "EXIT"
    print(f"== {os.path.basename(path)}  {clock(end).strip()} long, {len(rows)} lines")
    print(f"   ending: {'clean EXIT' if clean else 'NO EXIT LINE = the game crashed (or is still running): read the dump'}")
    print("   lines:", dict(sorted(tags.items())))
    for t, tag, rest in rows:
        if tag == "MARK":
            print(f"   MARK at {clock(t)}  {rest}")
    hitches = [(t, int(rest.split()[0])) for t, tag, rest in rows if tag == "HITCH"]
    if hitches:
        worst = max(hitches, key=lambda h: h[1])
        print(f"   hitches: {len(hitches)}, worst {worst[1]} ms at {clock(worst[0])}")
    gaps = [(t, rest) for t, tag, rest in rows if tag == "GAP"]
    if gaps:
        print(f"   pauses / menus / loads: {len(gaps)}")
    steps = [int(rest.split()[1]) for t, tag, rest in rows if tag == "SEC"]
    if steps:
        print(f"   player steps a second: median {sorted(steps)[len(steps) // 2]}, lowest {min(steps)}")
    stuck = [(t, rest) for t, tag, rest in rows if tag == "STUCK"]
    if stuck:
        print(f"   stuck cars ({len(stuck)}):")
        for t, rest in stuck[:30]:
            print(f"     {clock(t)}  {rest}")
    pol = [(t, rest) for t, tag, rest in rows if tag == "POL"]
    if pol:
        kinds = collections.Counter(r.split()[0] for _, r in pol)
        print(f"   police events: {dict(kinds)}")
    ai = [rest for t, tag, rest in rows if tag == "AI"]
    if ai:
        print(f"   AI decision changes: {len(ai)} ({collections.Counter(a.split()[0] for a in ai)})")
    cops = [(t, rest) for t, tag, rest in rows if tag == "STATE" and " cop " in rest]
    if cops:
        print(f"   cop state changes: {len(cops)}")


def show(rows, lo=None, hi=None, tag=None):
    for t, tg, rest in rows:
        if (lo is not None and t < lo) or (hi is not None and t > hi) or (tag and tg != tag):
            continue
        print(f"{clock(t)} {tg:6s} {rest}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("log", nargs="?", default="latest")
    ap.add_argument("--dir", default=os.path.join(GAME, "Play logs"))
    ap.add_argument("--mark", type=int)
    ap.add_argument("--window", type=float, default=30.0)
    ap.add_argument("--tag")
    ap.add_argument("--from", dest="lo", type=float)
    ap.add_argument("--to", dest="hi", type=float)
    a = ap.parse_args()
    logs = sorted(glob.glob(os.path.join(a.dir, "*.log")))
    if a.log == "list":
        for p in logs:
            rows = load(p)
            end = rows[-1][0] if rows else 0
            marks = sum(1 for r in rows if r[1] == "MARK")
            ok = rows and rows[-1][1] == "EXIT"
            print(f"{os.path.basename(p)}  {clock(end)}  {'clean' if ok else 'CRASH?'}  marks {marks}")
        return 0
    path = logs[-1] if a.log == "latest" and logs else a.log
    if not os.path.exists(path):
        sys.exit(f"no log: {path}")
    rows = load(path)
    if a.tag or a.lo is not None or a.hi is not None:
        show(rows, a.lo, a.hi, a.tag)
        return 0
    summary(path, rows)
    marks = [(t, rest) for t, tag, rest in rows if tag == "MARK"]
    for k, (t, rest) in enumerate(marks, 1):
        if a.mark and k != a.mark:
            continue
        print(f"\n== MARK #{k} at {clock(t)} (+-{a.window:g} s)")
        show([r for r in rows if r[1] not in ("CAR", "SEC")], t - a.window, t + a.window)
    return 0


if __name__ == "__main__":
    sys.exit(main())
