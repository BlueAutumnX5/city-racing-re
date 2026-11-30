r"""costprobe.py - READ-ONLY measure (2026-11-29): x86 instructions of one cr_traffic call in trafficdllcheck's scenes,
on the DLL that with_dll.py points racemod at (the real DLL in Unicorn). trafficdllcheck allows 200,000 per call;
this counts with a 50,000,000 budget: per frame of a 40-frame run, the heaviest and the mean.
USAGE  py investigations\2026-11-22-audio\with_dll.py <dll> investigations\2026-11-29-jams\costprobe.py"""
import os
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, ROOT)
import trafficdllcheck as T  # noqa: E402
from unicorn import UC_HOOK_CODE  # noqa: E402


def measure(label, setup, n=40, stock=None):
    w = T.World()
    a = setup(w)
    w.publish()
    counts = []
    for _ in range(n):
        w.set_stock(a, **(stock or {}))
        k = [0]
        h = w.mu.hook_add(UC_HOOK_CODE, lambda *x: k.__setitem__(0, k[0] + 1))
        w.d.call("cr_traffic", a, T.racemod.TRAFFIC_MGR + 0x28, w.r32(T.racemod.TRAFFIC_MGR + 0x128), count=50_000_000)
        w.mu.hook_del(h)
        counts.append(k[0])
    print(f"{label}: heaviest {max(counts):,}, mean {sum(counts) // len(counts):,} instructions per call, controls {w.ctrl(a)}")


def you_standing(w):
    a = w.add_car(T.line((T.L, -70), (T.L, 70)), 12, 6.0)
    w.add_car(T.line((T.L, -8), (T.L, 70)), 0, 0.0, role=0)
    return a


def free_road(w):
    return w.add_car(T.line((T.L, -70), (T.L, 70)), 5, 8.0)


measure("free road", free_road)
measure("go round your standing car", you_standing, stock=dict(throttle=1200.0))
