r"""walkdead.py - 2026-11-26: can the RACE walker (0x432b40, 2nd divide-by-links site 0x432b92) hit a dead cell?
Runs the REAL walker (racesim.Sim, Unicorn) with the player's installed extras and the installed World.pak, starting
from every cell within 10 cells of each dead driving-line cell (the walker's own search radius).  A start whose
nearest kind-3 cell is a dead one = rand() % 0 = a fault at 0x432b97.  Read-only (racesim patches only in memory).
usage: walkdead.py [extra names...]   (default: the player's saved extras)
"""
import json
import os
import struct
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, ROOT)
os.chdir(ROOT)
import racesim  # noqa: E402

names = sys.argv[1:] or json.load(open("racemod_state.json"))["extras"]
sim = racesim.Sim(names)
R = sim.route
dead = [i for i in range(360000) if R[i * 48] in (3, 4) and sim.mu.mem_read(racesim.ROUTE + i * 48 + 0x20, 1)[0] == 0]
print("patches:", len(names), "| dead line cells after the game's own rebuild:", [(i % 600, i // 600) for i in dead])
total = faults = 0
for d in dead:
    c0, r0 = d % 600, d // 600
    hit = []
    for r in range(r0 - 10, r0 + 11):
        for c in range(c0 - 10, c0 + 11):
            if not (0 <= c < 600 and 0 <= r < 600):
                continue
            i = r * 600 + c
            x, h, z = struct.unpack_from("<3f", R, i * 48 + 4)
            if x == 0 and z == 0:
                continue
            res = sim.race(0.5, start=i, seed=12345)
            total += 1
            if res["why"].startswith("EMU FAULT"):
                faults += 1
                hit.append((c, r, res["why"]))
    print(f"dead cell ({c0},{r0}): {len(hit)} faulting starts", hit[:6])
print(f"TOTAL starts {total}, faults {faults}")
