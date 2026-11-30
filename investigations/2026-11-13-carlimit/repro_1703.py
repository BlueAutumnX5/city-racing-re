"""The player's 17:03 crash, reproduced: method 0x00442b60 (it walks the car list at world load) from its real entry
with 3 cars, on the OLD carlimit table (the build the player crashed with) and on the FIXED one. Windows reported the
crash at game.exe + 0x42b9d = 0x00442b9d."""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE); sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))
import loopcheck as L, racemod
for label in ("FIXED table", "OLD table (the 17:03 build)"):
    if label.startswith("OLD"):
        L.use_old_table()
    m = L.Machine(True)
    every = set()
    for f in L._METHODS:
        every |= L.body(f)
    m.func = every
    cars = [L.CARS + 0x4000 * j for j in range(3)]
    m.setup(cars, 1)
    regs = {r: L.CARS + 0x4000 * 203 for r in L.REGS}
    regs["ecx"] = L.MGR
    o = m.run(0x00442B60, regs, [0, 0, 0, 0])
    print(f"{label:28s}: " + (f"ran to the end, {len(o[2])} calls (one per car + 3 set-up)" if not o[3]
                              else f"CRASH: {o[3][0]} at {o[3][1]:#010x}"))
