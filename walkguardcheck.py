r"""walkguardcheck.py - keeplinks' race walk guard (2026-11-26) on the game's REAL course walker 0x00432b40 in Unicorn
(racesim: the real walker + A* + the game's own link rebuild, the installed World.pak), old keeplinks vs now:
  1. a yellow box with NO links (made on purpose: its link count zeroed in emulated memory, so the check does not
     depend on the player's map): every start the OLD walker faults on (integer divide by zero at 0x00432b97) now
     ends cleanly with no course (eax 0, the stock "no box" result) - and no start faults
  2. a normal map: the very same course as before, cell for cell, for 300 random starts x seeds
  3. the player's own map (whatever lone boxes it has now): starts within 10 cells of each -> no fault
"""
import os
import random
import struct
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, ROOT)
os.chdir(ROOT)
import racemod  # noqa: E402
import racesim  # noqa: E402

OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


racemod.PATCHES["keeplinks_old"] = [p for p in racemod.PATCHES["keeplinks"]
                                    if not (p[0] == 0x00432B92 or p[0] == racemod.WG_CAVE)]
assert len(racemod.PATCHES["keeplinks_old"]) == len(racemod.PATCHES["keeplinks"]) - 2
OLD = ["modsect", "hlsect", "keeplinks_old", "linkpath"]
NEW = ["modsect", "hlsect", "keeplinks", "linkpath"]


def clean(sim):
    """racesim leaks CPU state when the game's code faults mid-run (x87 stack left loaded): every later run of that
    Sim then reads garbage distances and hides further faults. Restore the CPU registers (Unicorn context, FPU
    included) before every run, so each course starts from the same clean state as a fresh Sim."""
    ctx, race = sim.mu.context_save(), sim.race

    def run(*a, **k):
        sim.mu.context_restore(ctx)
        return race(*a, **k)
    sim.race = run
    return sim


def deg(sim, i):
    return sim.mu.mem_read(racesim.ROUTE + i * 48 + 0x20, 1)[0]


def starts_near(sim, i, rad=10):
    c0, r0 = i % 600, i // 600
    for r in range(r0 - rad, r0 + rad + 1):
        for c in range(c0 - rad, c0 + rad + 1):
            if 0 <= c < 600 and 0 <= r < 600:
                k = r * 600 + c
                x, _, z = struct.unpack_from("<3f", sim.route, k * 48 + 4)
                if x or z:
                    yield k


print("walkguardcheck: race walk start next to a yellow box with no links")
old, new = clean(racesim.Sim(OLD)), clean(racesim.Sim(NEW))
wg = bytes(old.mu.mem_read(0x00432B92, 7)), bytes(new.mu.mem_read(0x00432B92, 7))
check(f"old walker has the factory divide at 0x00432b92 ({wg[0].hex(' ')}), new jumps to the guard ({wg[1].hex(' ')})",
      wg[0] == bytes.fromhex("0fb64f2099f7f9") and wg[1][0] == 0xE9)

# ---- 2. same courses on a normal map (before any box is zeroed)
rng = random.Random(20261126)
same = diff = 0
for n in range(300):
    st, sd, pr = rng.choice(old.k3), rng.getrandbits(32), rng.random()
    random.seed(n)
    a = old.race(pr, start=st, seed=sd)
    random.seed(n)
    b = new.race(pr, start=st, seed=sd)
    if (a["why"], a["count"], a["cells"]) == (b["why"], b["count"], b["cells"]):
        same += 1
    else:
        diff += 1
check(f"normal map: the same course cell for cell from 300 random starts x seeds ({same} same, {diff} different)",
      diff == 0 and same == 300)

# ---- 1. a box with no links, made on purpose
found = None
for i in old.k3[1000::97]:
    if deg(old, i) != 2:
        continue
    old.mu.mem_write(racesim.ROUTE + i * 48 + 0x20, b"\0")
    bad = [k for k in starts_near(old, i) if old.race(0.5, start=k, seed=7)["why"] == "EMU FAULT @0x00432b97"]
    if bad:
        found = (i, bad)
        break
    old.mu.mem_write(racesim.ROUTE + i * 48 + 0x20, b"\x02")
check("a lone box found whose start spots make the OLD walker divide by zero at 0x00432b97"
      + (f" (cell {found[0] % 600},{found[0] // 600}: {len(found[1])} spots)" if found else ""), found)
if found:
    i, bad = found
    new.mu.mem_write(racesim.ROUTE + i * 48 + 0x20, b"\0")
    res = [new.race(0.5, start=k, seed=7) for k in bad]
    check(f"the NEW walker on those {len(bad)} spots: no fault, no course (eax 0 like the stock 'no box' exit)",
          all(not r["ok"] and not r["why"].startswith("EMU") and r["count"] == 0 for r in res))
    allnew = [new.race(0.5, start=k, seed=s)["why"] for k in starts_near(new, i) for s in (7, 99)]
    check(f"the NEW walker from every spot within 10 cells x 2 seeds: {len(allnew)} starts, "
          f"{sum(w.startswith('EMU') for w in allnew)} faults", not any(w.startswith("EMU") for w in allnew))

# ---- 3. the player's own map
pl = clean(racesim.Sim(NEW))
dead = [i for i in pl.k3 if deg(pl, i) == 0]
runs = [pl.race(0.5, start=k, seed=s)["why"] for d in dead for k in starts_near(pl, d) for s in (7, 12345)]
check(f"the player's map: lone yellow boxes {[(d % 600, d // 600) for d in dead]}, {len(runs)} starts near them, "
      f"{sum(w.startswith('EMU') for w in runs)} faults", not any(w.startswith("EMU") for w in runs))

print(f"walkguardcheck: {sum(OK)}/{len(OK)} checks OK{'' if all(OK) else ' - FAILED'}")
sys.exit(0 if all(OK) else 1)
