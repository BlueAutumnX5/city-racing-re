r"""rayworld_probe.py - READ-ONLY look at the Bullet collision world of a running game.exe (for the faster raycast,
2026-11-15). Opens the process with VM_READ only: it cannot change anything.

The game's one ray entry (castRay 0x00538400 -> btCollisionWorld::rayTest 0x0051e8f0) loops over EVERY collision
object: count [world+8], array [world+0x10]; per object: proxy [obj+0xa4] (filter group word at +4), shape [obj+0xa8]
(vtable slot 1 getAabb(worldTransform at obj+4)). This probe reports what that list holds and how it changes.

Assumed btCollisionObject layout (Bullet 2.4x/2.5x; the probe prints raw dwords so it can be checked):
    +0x04 world transform (3 basis rows x 16 B, origin at +0x34), +0xa4 broadphase proxy, +0xa8 shape,
    +0xac collision flags (1 static, 2 kinematic, 4 no contact response) - TO BE CONFIRMED from the dump

USAGE  py re-tools\rayworld_probe.py [seconds-to-watch]      (default 60)
"""
import collections
import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402

WORLD = 0x02610028
RAYCASTER = 0x0261002C


def snapshot(p):
    world = p.u32(WORLD)
    n = p.u32(world + 8)
    arr = p.u32(world + 0x10)
    raw = p.read(arr, 4 * n) if n else b""
    return world, n, arr, list(struct.unpack(f"<{n}I", raw))


def main():
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 60.0
    pid = find_pid()
    if not pid:
        print("game.exe is not running")
        return 1
    p = Proc(pid)
    world, n, arr, objs = snapshot(p)
    rc = p.u32(RAYCASTER)
    print(f"world {world:#x}  raycaster {rc:#x} -> its world [rc+4] {p.u32(rc + 4):#x}  "
          f"count {n}  capacity? [+0xc] {p.u32(world + 0xc)}  array {arr:#x}")
    print("\nfirst 6 objects, raw dwords +0xa0..+0xdc:")
    for o in objs[:6]:
        d = struct.unpack("<16I", p.read(o + 0xa0, 64))
        print(f"  {o:#x}: " + " ".join(f"{x:08x}" for x in d))
    flags = collections.Counter()
    shapes = collections.Counter()
    groups = collections.Counter()
    xs, zs = [], []
    per_flag_shape = collections.Counter()
    for o in objs:
        f = p.u32(o + 0xac)
        sh = p.u32(o + 0xa8)
        st = p.u32(sh + 4) if sh else -1
        px = p.u32(o + 0xa4)
        g = struct.unpack("<hh", p.read(px + 4, 4)) if px else (None, None)
        x, y, z = struct.unpack("<3f", p.read(o + 0x34, 12))
        flags[f] += 1
        shapes[st] += 1
        groups[g] += 1
        per_flag_shape[(f, st)] += 1
        xs.append(x)
        zs.append(z)
    print(f"\ncollision flags (+0xac): {dict(flags)}")
    print(f"shape types ([shape+4]): {dict(shapes)}")
    print(f"(flags, shape type): {dict(per_flag_shape)}")
    print(f"proxy (group, mask): {dict(groups.most_common(8))}")
    if xs:
        print(f"origins x {min(xs):.0f}..{max(xs):.0f}, z {min(zs):.0f}..{max(zs):.0f}")
    # churn
    # sleep states (+0xb8, Bullet activation state: 1 active, 2 sleeping, 3 wants sleep, 4 never sleeps, 5 no sim)
    act = collections.Counter()
    pos0 = {}
    for o in objs:
        f = p.u32(o + 0xac)
        act[(f, p.u32(o + 0xb8))] += 1
        if f & 1 == 0:
            pos0[o] = struct.unpack("<3f", p.read(o + 0x34, 12))
    print(f"(flags, activation +0xb8): {dict(act)}")
    time.sleep(3.0)
    moved = collections.Counter()
    for o, a in pos0.items():
        try:
            b = struct.unpack("<3f", p.read(o + 0x34, 12))
            st = p.u32(o + 0xb8)
        except OSError:
            moved["gone"] += 1
            continue
        mv = max(abs(x - y) for x, y in zip(a, b)) > 0.01
        moved[(st, "moved" if mv else "still")] += 1
    print(f"movable objects over 3 s, (activation now, moved?): {dict(moved)}")
    print(f"\nwatching the list for {secs:.0f} s (drive around; nothing is changed) ...")
    prev = objs
    prev_set = set(objs)
    stat = {o: p.u32(o + 0xac) for o in objs}
    t0 = time.time()
    adds = removes = moved_idx = static_changes = 0
    samples = 0
    while time.time() - t0 < secs and p.alive():
        time.sleep(0.05)
        try:
            _, n2, _, cur = snapshot(p)
        except OSError:
            continue
        samples += 1
        cs = set(cur)
        a = cs - prev_set
        r = prev_set - cs
        adds += len(a)
        removes += len(r)
        for o in a:
            try:
                stat[o] = p.u32(o + 0xac)
            except OSError:
                stat[o] = -1
        static_changes += sum(1 for o in a | r if stat.get(o, -1) & 1 == 1)
        common = [o for o in cur if o in prev_set]
        pos_prev = {o: i for i, o in enumerate(prev)}
        moved_idx += sum(1 for i, o in enumerate(cur) if o in pos_prev and pos_prev[o] != i)
        prev, prev_set = cur, cs
    print(f"{samples} samples: added {adds}, removed {removes} (of them STATIC {static_changes}), "
          f"objects whose list position changed {moved_idx}, count now {len(prev)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
