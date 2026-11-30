r"""fastrays_watch.py - READ-ONLY: the `fastrays` counters of a running game.exe (2026-11-15). Opens the process with
VM_READ only; it cannot change anything.

The door (racemod FR_STATS, crdrive lib.rs FRS_*) counts: rays the grid served, fallbacks to the original loop,
rebuilds, and in CHECK mode the rays checked, MISMATCHES (the new way's answer differed from the original's), and the
real CPU cycles both ways took. Prints a line every 5 s and a summary when the game exits or after the given minutes.

USAGE  py re-tools\fastrays_watch.py [minutes]        (default 10)
"""
import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import racemod  # noqa: E402
from livewatch import Proc, find_pid  # noqa: E402


def read(p):
    st = struct.unpack("<32I", p.read(racemod.FR_STATS, 128))
    state, _fn, gen = struct.unpack("<iII", p.read(racemod.FR_STATE, 12))
    return state, gen, st


def line(state, gen, st, prev=None):
    rays, fb, reb, chk, mis, cand, cmax, obj, live, alw = st[:10]
    co, cf = st[10] | st[11] << 32, st[12] | st[13] << 32
    s = (f"door {'ready' if state == 1 else 'NO DLL' if state == -1 else 'not used yet'} | steps {gen} | "
         f"rays by the grid {rays}, fallbacks {fb}, rebuilds {reb} | world {obj} objects ({live} live, {alw} always) | "
         f"{cand / max(rays, 1):.0f} per ray handed to the original (max {cmax}) | wheel rays {st[16]} "
         f"({st[17] / max(st[16], 1):.0f} objects each), other rays {st[18]}")
    if chk:
        s += (f" | CHECK: {chk} rays, MISMATCHES {mis} | cycles per ray: original {co / chk:,.0f}, "
              f"new {cf / chk:,.0f} = {co / max(cf, 1):.1f}x faster")
        if mis:
            s += f" | last mismatch objects {st[14]:#x} / {st[15]:#x}"
    return s


def main():
    minutes = float(sys.argv[1]) if len(sys.argv) > 1 else 10.0
    pid = find_pid()
    if not pid:
        print("game.exe is not running")
        return 1
    p = Proc(pid)
    head = p.read(racemod.FR_CAVE, 6)
    if head[:2] != bytes.fromhex("833d"):
        print("this game.exe has no fastrays door (tick 'Faster rays' and Apply)")
        return 1
    t0 = time.time()
    last = None
    while p.alive() and time.time() - t0 < minutes * 60:
        try:
            last = read(p)
            print(time.strftime("%H:%M:%S"), line(*last), flush=True)
        except OSError:
            pass
        time.sleep(5)
    if last:
        print("\nSUMMARY:", line(*last))
    return 0


if __name__ == "__main__":
    sys.exit(main())
