r"""trafficjoin.py - READ ONLY (2026-11-28): the traffic half of `hairpins` against the GAME'S OWN route builder.
racesim loads game.exe + the player's World into Unicorn (the game's graph rebuild); this calls the traffic route
builder 0x00432760 (thiscall map 0x012d0ce0: route out, &count, &start, &far, 3, 3, 20) exactly as crdrive's
cr_hp_traffic does - start = old route[count - 2], far = start + 100 m along old[count - 2] -> old[count - 1] - for
every traffic route renewal recorded live (routes_*.jsonl, old routes <= 64 points), then joins it like
hairpin::merge_route (a Python mirror) and measures:
  - joins: the new route starts within HP_JOIN (6 m) of the stock start
  - the step at the join: old[count - 3] -> new[0] -> new[1] (turn angle) and new[0]'s sideways offset from the old
    line; REVERSED new routes (cos < -0.5 to the old direction) -> a zig-zag once joined
USAGE  py trafficjoin.py [routes_*.jsonl]"""
import glob
import json
import math
import os
import struct
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
import racesim  # noqa: E402
from unicorn.x86_const import UC_X86_REG_ECX, UC_X86_REG_ESP  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
HP_JOIN, HP_PAST, HP_BACK, KEEP_BEHIND = 8.0, 0.5, 0.5, 2   # = hairpin.rs
BUILD = 0x00432760
OUT, NCNT, ARGS = racesim.SCR + 0x10000, racesim.SCR + 0x20000, racesim.SCR + 0x20010


def build(sim, start, far):
    mu = sim.mu
    mu.mem_write(ARGS, struct.pack("<6f", *start, *far))
    mu.mem_write(NCNT, bytes(4))
    sp = racesim.STACK + 0xF0000
    args = [OUT, NCNT, ARGS, ARGS + 12, 3, 3, 20]
    frame = struct.pack("<I", racesim.MAGIC) + b"".join(struct.pack("<I", a) for a in args)
    sp -= len(frame)
    mu.mem_write(sp, frame)
    mu.mem_write(racesim.MAGIC, b"\xf4")
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.reg_write(UC_X86_REG_ECX, racesim.THIS)
    mu.emu_start(BUILD, racesim.MAGIC, count=50_000_000)
    n = struct.unpack("<I", mu.mem_read(NCNT, 4))[0]
    return [struct.unpack_from("<3f", mu.mem_read(OUT + 12 * i, 12)) for i in range(min(n, 512))]


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else max(glob.glob(os.path.join(HERE, "routes_*.jsonl")))
    ev = [json.loads(l) for l in open(path, encoding="utf-8")]
    ev = [e for e in ev if e["role"] == "traffic" and e["old"]["st"] == 2 and 3 <= e["old"]["cnt"] <= 64]
    sim = racesim.Sim(["modsect", "hlsect", "keeplinks", "linkpath"])
    print(f"{path}: {len(ev)} traffic renewals; the builder on {os.environ.get('RACESIM_WORLD', 'the live World')}")
    stats = dict(n=0, built=0, joined=0, none_past=0, far_start=0, reversed=0, short=0)
    turns, sides, joins = [], [], []
    for e in ev:
        o = e["old"]
        P = [tuple(p) for p in o["pts"]]
        cnt = o["cnt"]
        s, last = P[cnt - 2], P[cnt - 1]
        d = [last[k] - s[k] for k in range(3)]
        L = math.sqrt(sum(v * v for v in d))
        k = 100.0 / L if L else 0.0
        far = tuple(s[i] + d[i] * k for i in range(3))
        stats["n"] += 1
        new = build(sim, s, far)
        if len(new) < 2:
            stats["short"] += 1
            continue
        stats["built"] += 1
        # hairpin::merge_route (mirror): all old points stay; the new ones from the first past the old end
        ho = (d[0] / (L or 1), d[2] / (L or 1))
        e = last
        past = lambda p: (p[0] - e[0]) * ho[0] + (p[2] - e[2]) * ho[1]
        k0 = next((i for i, p in enumerate(new) if past(p) > HP_PAST), None)
        if k0 is None:
            stats["none_past"] += 1
            continue
        j = math.hypot(new[k0][0] - e[0], new[k0][2] - e[2])
        joins.append(j)
        if j > HP_JOIN:
            stats["far_start"] += 1
            continue
        if k0 + 1 < len(new):
            h = (new[k0 + 1][0] - new[k0][0], new[k0 + 1][2] - new[k0][2])
            if h[0] * ho[0] + h[1] * ho[1] < -HP_BACK * math.hypot(*h):
                stats["reversed"] += 1
                continue
        stats["joined"] += 1
        # the joined route's corner at the old end: old[c-2] -> old[c-1] -> new[k0] (and on to new[k0+1])
        b = new[k0]
        h0 = ho
        h1 = (b[0] - e[0], b[2] - e[2])
        dot = (h0[0] * h1[0] + h0[1] * h1[1]) / (math.hypot(*h1) or 1)
        turns.append(math.degrees(math.acos(max(-1, min(1, dot)))))
        sides.append(abs(h1[0] * ho[1] - h1[1] * ho[0]))       # new[k0] sideways from the old end's line
    q = lambda L, f: sorted(L)[int(f * (len(L) - 1))] if L else float("nan")
    print(stats)
    print(f"join step |first new point past the old end - old end|: p50 {q(joins, .5):.2f} p90 {q(joins, .9):.2f} max {max(joins):.2f} m")
    print(f"turn at the join (old end direction vs old end -> new point): p50 {q(turns, .5):.1f} p90 {q(turns, .9):.1f} "
          f"p99 {q(turns, .99):.1f} max {max(turns):.1f} deg;  > 60 deg: {sum(t > 60 for t in turns)}")
    print(f"the joined point sideways from the old end line: p50 {q(sides, .5):.2f} p90 {q(sides, .9):.2f} max {max(sides):.2f} m")
    return 0


if __name__ == "__main__":
    sys.exit(main())
