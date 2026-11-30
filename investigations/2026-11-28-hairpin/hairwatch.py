r"""hairwatch.py - READ ONLY (2026-11-28): how far do AI cars drive INSIDE their own route at bends?
10x a second, every traffic / racer / police car in AI state 2 / 3 / 4: its position against the polyline of its own
route (+0x1ecc, points target-3 .. target+4) -> the signed sideways distance from the nearest segment (+ = to the
INSIDE of the local bend), the bend there (heading change over the 2 points before + 2 after the nearest point) and
the speed. Writes hairwatch_<time>.jsonl next to this file; the summary at the end splits by role and bend size.
USAGE  py hairwatch.py [minutes]   (default 5; stops when the game exits)"""
import json
import math
import os
import struct
import sys
import time

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
sys.path.insert(0, os.path.join(WORK, "re-tools"))
from livewatch import Proc, find_pid  # noqa: E402

PLAYER, MGR, CL_LIST = 0x012D0C88, 0x02649368, 0x02711000 + 0x153000
ROLES = {1: "racer", 2: "police", 3: "traffic"}
HERE = os.path.dirname(os.path.abspath(__file__))


def head(a, b):
    return math.atan2(b[0] - a[0], b[1] - a[1])


def wrap(a):
    return (a + math.pi) % (2 * math.pi) - math.pi


def measure(P, pos):
    """nearest segment of polyline P (xz) to pos: (index, signed lateral + = left of travel, along t)"""
    best = None
    for j in range(len(P) - 1):
        a, c = P[j], P[j + 1]
        dx, dz = c[0] - a[0], c[1] - a[1]
        l2 = dx * dx + dz * dz
        if l2 < 1e-6:
            continue
        t = max(0.0, min(1.0, ((pos[0] - a[0]) * dx + (pos[1] - a[1]) * dz) / l2))
        qx, qz = a[0] + dx * t, a[1] + dz * t
        d = math.hypot(pos[0] - qx, pos[1] - qz)
        if best is None or d < best[0]:
            # left of travel (x right, z forward: left = cross > 0 with this sign convention)
            side = dx * (pos[1] - a[1]) - dz * (pos[0] - a[0])
            best = (d, j, math.copysign(d, side))
    return best


def sample(p, me):
    n = p.u32(MGR + 0x128)
    try:
        lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
    except OSError:
        lst = MGR + 0x28
    out = []
    for i in range(min(n, 1024)):
        c = p.u32(lst + 4 * i)
        if not c or c == me:
            continue
        role = ROLES.get(p.u32(c + 0xC8C) & 0xFF)
        st = p.u32(c + 0x1E74)
        if not role or st not in (2, 3, 4):
            continue
        cnt, tgt = p.u32(c + 0x7F44), p.u32(c + 0x7F48)
        if not 4 <= cnt <= 4000 or tgt >= cnt:
            continue
        k0, k1 = max(0, tgt - 3), min(cnt, tgt + 5)
        raw = p.read(c + 0x1ECC + 12 * k0, 12 * (k1 - k0))
        P = [struct.unpack_from("<3f", raw, 12 * k)[0::2] for k in range(k1 - k0)]
        x, _, z = struct.unpack("<3f", p.read(c + 0xA18, 12))
        m = measure(P, (x, z))
        if not m:
            continue
        d, j, lat = m
        # the bend around the nearest segment: heading change from 2 segments before to 2 after
        a0, a1 = max(0, j - 2), min(len(P) - 2, j + 2)
        bend = 0.0
        for q in range(a0, a1):
            bend += wrap(head(P[q + 1], P[q + 2]) - head(P[q], P[q + 1]))
        inside = lat if bend > 0 else -lat  # + = toward the inside of the bend (left bend: inside = left)
        v = struct.unpack("<f", p.read(c + 0x7F70, 4))[0]
        out.append({"id": c, "role": role, "st": st, "x": round(x, 1), "z": round(z, 1), "v": round(v, 1),
                    "lat": round(lat, 2), "bend": round(math.degrees(bend), 1), "inside": round(inside, 2)})
    return out


ROUTE_MAX = 64
_last = {}


def route_events(p, me, t):
    """every AI car whose route changed since the last sample (count or the first point): its old route (as last
    seen) + target, the new route, its position / heading / speed now (the ROUTE RENEWAL, 2026-11-28)"""
    n = p.u32(MGR + 0x128)
    try:
        lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
    except OSError:
        lst = MGR + 0x28
    ev = []
    for i in range(min(n, 1024)):
        c = p.u32(lst + 4 * i)
        if not c or c == me:
            continue
        role = ROLES.get(p.u32(c + 0xC8C) & 0xFF)
        if not role:
            continue
        cnt, tgt = p.u32(c + 0x7F44), p.u32(c + 0x7F48)
        if not 0 < cnt <= 4000:
            continue
        k = min(cnt, ROUTE_MAX)
        raw = p.read(c + 0x1ECC + 0, 12 * k)
        pts = [tuple(round(v, 2) for v in struct.unpack_from("<3f", raw, 12 * j)) for j in range(k)]
        x, y, z = struct.unpack("<3f", p.read(c + 0xA18, 12))
        fx, _, fz = struct.unpack("<3f", p.read(c + 0x20, 12))
        v = struct.unpack("<f", p.read(c + 0x7F70, 4))[0]
        old = _last.get(c)
        now = {"cnt": cnt, "tgt": tgt, "pts": pts, "pos": [round(x, 2), round(y, 2), round(z, 2)],
               "f": [round(fx, 3), round(fz, 3)], "v": round(v, 1), "st": p.u32(c + 0x1E74), "t": t}
        if old and (old["cnt"] != cnt or old["pts"][:1] != pts[:1]) \
                and math.hypot(old["pos"][0] - x, old["pos"][2] - z) < 5:
            ev.append({"id": c, "role": role, "old": old, "new": now})
        _last[c] = now
    return ev


def summary(rows):
    print("\nrole     bend      samples  inside>2m  inside>3m  max inside  mean |lat|")
    for role in ("traffic", "racer", "police"):
        for lo, hi, name in ((0, 15, "straight"), (15, 45, "15-45 deg"), (45, 90, "45-90 deg"), (90, 400, ">90 deg")):
            r = [s for s in rows if s["role"] == role and lo <= abs(s["bend"]) < hi and s["v"] > 5]
            if not r:
                continue
            ins = [s["inside"] for s in r]
            print(f"{role:8} {name:9} {len(r):8} {sum(i > 2 for i in ins):10} {sum(i > 3 for i in ins):10} "
                  f"{max(ins):10.2f} {sum(abs(s['lat']) for s in r) / len(r):11.2f}")


def main():
    minutes = float(sys.argv[1]) if len(sys.argv) > 1 else 5.0
    if sys.argv[1:2] == ["--report"]:
        rows = [s for ln in open(sys.argv[2], encoding="utf-8") for s in json.loads(ln)["cars"]]
        summary(rows)
        return 0
    pid = find_pid()
    if not pid:
        print("game.exe not running")
        return 1
    p = Proc(pid)
    stamp = time.strftime("%Y%m%d_%H%M%S")
    path = os.path.join(HERE, f"hairwatch_{stamp}.jsonl")
    rpath = os.path.join(HERE, f"routes_{stamp}.jsonl")
    rows = []
    nev = 0
    t0 = time.time()
    with open(path, "w", encoding="utf-8") as fh, open(rpath, "w", encoding="utf-8") as fr:
        while p.alive() and time.time() - t0 < minutes * 60:
            time.sleep(0.1)
            try:
                me = p.u32(PLAYER)
                t = round(time.time() - t0, 2)
                cars = sample(p, me) if me else []
                ev = route_events(p, me, t) if me else []
                mx, _, mz = struct.unpack("<3f", p.read(me + 0xA18, 12)) if me else (0, 0, 0)
            except OSError:
                continue
            rows += cars
            for e in ev:
                fr.write(json.dumps(e) + "\n")
            nev += len(ev)
            fh.write(json.dumps({"t": t, "you": [round(mx, 1), round(mz, 1)], "cars": cars}) + "\n")
    print(f"{len(rows)} car samples -> {path}\n{nev} route changes -> {rpath}")
    summary(rows)
    return 0


if __name__ == "__main__":
    sys.exit(main())
