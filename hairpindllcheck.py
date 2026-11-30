r"""hairpindllcheck.py - the REAL crdrive.dll cr_hp_racer / cr_hp_traffic (racemod `hairpins`, list item #9, 2026-11-28)
in Unicorn on the built exe (drivetrain, hairpins, keeplinks, linkpath) WITH the player's World loaded by the game's own
graph rebuild (as racesim does), so cr_hp_traffic calls the game's REAL route builder 0x00432760. The decisions are
proven in cargo (hairpin_tests: the old-vs-new sim on the player's roads); this proves the DLL reads / writes the
game's memory and calls the builder correctly. (racemod.DT_DLL_SRC = the Apply path; with_dll.py points at a WIP DLL.)
  RACER (fake car, its matrix yawed 35 deg, a left hairpin R 7 m, 4 m points, the brain's aim route[target + 4] + one
  car width sideways):
  1 the hairpin: answer 1, the local direction +0x7f4c rewritten to a unit vector (y 0) that points at a place ON
    the route (+ the same offset) nearer than the brain's aim - equal to the Python mirror of racer_trim + the car's
    frame; at 80 km/h the throttle 0 and the pedal set (the braking plan), at 20 km/h the brain's own speed kept
  2 a straight road: answer 0, nothing written (direction, throttle, pedal untouched)
  3 the car 6 m off its route (recovering): answer 0, nothing written
  TRAFFIC (routes the player's traffic really drove, recorded 11-28: routes_*.jsonl):
  4 8 points before the end: answer 1 on most; then ALL the old points from target - 2 still there in order, the new
    ones start past the old end (<= 8 m) and run on; count / target written so the same point is driven to
  5 the same car again at once: answer 0 (the route is long again) and the builder is not called
  6 more than 8 points left: answer 0, the builder never called, the route untouched
  7 esp / ebx / esi / edi / ebp kept across every call
    hairpindllcheck.py      exit 0 = all passed"""
import glob
import json
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import assets  # noqa: E402
import crpak  # noqa: E402
import drivesim  # noqa: E402
import drivesim2  # noqa: E402
import racemod  # noqa: E402
import racesim  # noqa: E402
from unicorn import UC_HOOK_CODE, UC_PROT_ALL  # noqa: E402
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI,  # noqa: E402
                               UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP)

AREA = 0x08000000
CAR = AREA
ROUTES = sorted(glob.glob(os.path.join(HERE, "investigations", "2026-11-28-hairpin", "routes_*.jsonl")))
OK = []
TOL, SEARCH, AIM_OFF, CAR_OFF = 2.5, 6, 3.0, 4.0           # = hairpin.rs


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class World:
    def __init__(self):
        exe = drivesim.build(["drivetrain", "hairpins", "keeplinks", "linkpath"])
        self.d = drivesim2.DCar(exe)
        mu = self.mu = self.d.mu
        mu.mem_map(AREA, 0x100000, UC_PROT_ALL)
        mu.mem_map(racesim.STACK, 0x100000, UC_PROT_ALL)
        # rand(): the same LCG as racesim (the CRT's reads per-thread data through fs)
        self.seed = 12345
        self.mul = struct.unpack("<I", mu.mem_read(0x0054ABAD, 4))[0]
        self.add = struct.unpack("<I", mu.mem_read(0x0054ABB3, 4))[0]
        mu.hook_add(UC_HOOK_CODE, self._rand, begin=racesim.RAND, end=racesim.RAND)
        self.builds = 0
        mu.hook_add(UC_HOOK_CODE, self._build, begin=0x00432760, end=0x00432760)
        # the player's World + the game's own graph rebuild (racesim.Sim does the same)
        e, _, p, _ = crpak.load_archive(os.environ.get("RACESIM_WORLD", assets.LIVE), "World")
        files = {n: pl for (n, _, _), pl in zip(e, p)}
        mu.mem_write(racesim.ROUTE, files["Data/Landscape/GlobalRoute.dat"])
        mu.mem_write(racesim.WAYPT, files["Data/Landscape/WayPointsMap.dat"])
        mu.reg_write(UC_X86_REG_ESP, racesim.STACK + 0xF0000)
        mu.reg_write(UC_X86_REG_EBP, racesim.THIS)
        mu.emu_start(racesim.REBUILD_FROM, racesim.REBUILD_TO)
        mu.mem_write(racesim.THIS + 0x100, struct.pack("<f", 2400.0))
        mu.mem_write(racesim.THIS + 0x104, struct.pack("<I", 600))
        mu.mem_write(racesim.THIS + 0x110, struct.pack("<f", 4.0))

    def _rand(self, uc, a, s, _):
        self.seed = (self.seed * self.mul + self.add) & 0xFFFFFFFF
        esp = uc.reg_read(UC_X86_REG_ESP)
        uc.reg_write(UC_X86_REG_EAX, (self.seed >> 16) & 0x7FFF)
        uc.reg_write(UC_X86_REG_ESP, esp + 4)
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(esp, 4))[0])

    def _build(self, uc, a, s, _):
        self.builds += 1

    def wf(self, a, *v):
        self.mu.mem_write(a, struct.pack("<" + "f" * len(v), *v))

    def rf(self, a, n=1):
        v = struct.unpack("<" + "f" * n, self.mu.mem_read(a, 4 * n))
        return v if n > 1 else v[0]

    def w32(self, a, v):
        self.mu.mem_write(a, struct.pack("<I", v))

    def r32(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def route(self, c, pts, tgt):
        for i, p in enumerate(pts):
            self.wf(c + 0x1ECC + 12 * i, *p)
        self.w32(c + 0x7F44, len(pts))
        self.w32(c + 0x7F48, tgt)

    def call(self, fn, c):
        mu = self.mu
        regs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: 0x2222, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0x4444}
        for r, v in regs.items():
            mu.reg_write(r, v)
        esp0 = self.d.STACK + 0x9000 - 4
        ans = self.d.call(fn, c, count=80_000_000)
        kept = all(mu.reg_read(r) == v for r, v in regs.items()) and mu.reg_read(UC_X86_REG_ESP) == esp0
        return ans, kept


def hairpin_route():
    pts, R, lead = [], 7.0, 40.0
    s = 0.0
    while s < lead:
        pts.append((0.0, s))
        s += 4.0
    t = 0.0
    while t < math.pi * R:
        th = t / R
        pts.append((-R + R * math.cos(th), lead + R * math.sin(th)))
        t += 4.0
    end = (-2 * R, lead)
    for k in range(1, 12):
        pts.append((end[0], end[1] - 4.0 * k))
    return pts


def seg_dist(p, a, b):
    dx, dz = b[0] - a[0], b[1] - a[1]
    l2 = dx * dx + dz * dz
    t = 0.0 if l2 < 1e-9 else max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2))
    return math.hypot(p[0] - a[0] - dx * t, p[1] - a[1] - dz * t)


def trim_mirror(pos, route, tgt, aim):
    """Python mirror of hairpin::racer_trim -> the steering point (x, z) or None"""
    n = len(route)
    hi = min(tgt + SEARCH, n - 1)
    ia = min(range(tgt, hi + 1), key=lambda k: math.dist(aim, route[k]))
    if math.dist(aim, route[ia]) > AIM_OFF or ia <= tgt + 1:
        return None
    lo = max(tgt - 1, 0)
    if min(seg_dist(pos, route[j], route[j + 1]) for j in range(lo, ia)) > CAR_OFF:
        return None
    off = (aim[0] - route[ia][0], aim[1] - route[ia][1])
    at = lambda k: (route[k][0] + off[0], route[k][1] + off[1])
    clean = lambda c, last: all(seg_dist(at(j), pos, c) <= TOL for j in range(tgt, last + 1))
    if clean(at(ia), ia - 1):
        return None
    k = ia
    while k > tgt + 1 and not clean(at(k - 1), k - 2):
        k -= 1
    if k == tgt + 1:
        return at(k - 1)
    a, b = at(k - 1), at(k)
    lo_t, hi_t = 0.0, 1.0
    for _ in range(12):
        m = (lo_t + hi_t) / 2
        if clean((a[0] + (b[0] - a[0]) * m, a[1] + (b[1] - a[1]) * m), k - 1):
            lo_t = m
        else:
            hi_t = m
    return (a[0] + (b[0] - a[0]) * lo_t, a[1] + (b[1] - a[1]) * lo_t)


def plan_mirror(pos, route, tgt):
    """Python mirror of hairpin::plan_speed (km/h or inf)"""
    A_LAT, BRAKE, PTS, AIM = 12.0, 8.0, 16, 4
    n = len(route)
    lo, hi = max(tgt - 1, 0), min(tgt + 2, n - 1)
    if min(seg_dist(pos, route[j], route[j + 1]) for j in range(lo, hi)) > CAR_OFF:
        return float("inf")

    def tight(j):
        if j < AIM or j >= n:
            return False
        a = route[j - AIM]
        return any(seg_dist(route[m], a, route[j]) > TOL for m in range(j - AIM + 1, j))

    def circle_r(a, b, c):
        ab, ac, bc = (b[0] - a[0], b[1] - a[1]), (c[0] - a[0], c[1] - a[1]), (c[0] - b[0], c[1] - b[1])
        cr = abs(ab[1] * ac[0] - ab[0] * ac[1])
        return float("inf") if cr < 1e-4 else math.hypot(*ab) * math.hypot(*ac) * math.hypot(*bc) / (2 * cr)
    s = math.dist(route[tgt], pos)
    best = float("inf")
    for j in range(tgt, min(tgt + PTS, n - 1)):
        if j >= 2 and j + 2 < n and tight(j):
            r = circle_r(route[j - 2], route[j], route[j + 2])
            best = min(best, math.sqrt(A_LAT * (r + TOL) + 2 * BRAKE * s) * 3.6)
        s += math.dist(route[j + 1], route[j])
    return best


def racer_case(W, route, tgt, kmh, shift=0.0, yaw_deg=35.0):
    c = CAR
    W.mu.mem_write(c, bytes(0x9000))
    y = 5.0
    W.route(c, [(x, y, z) for x, z in route], tgt)
    # the car at route[tgt] - 1 m back along the road (+ a sideways shift), its matrix yawed
    h = math.atan2(route[tgt + 1][0] - route[tgt][0], route[tgt + 1][1] - route[tgt][1]) + math.radians(yaw_deg) * 0.1
    fwd = (math.sin(h), 0.0, math.cos(h))
    right = (math.cos(h), 0.0, -math.sin(h))
    pos = (route[tgt][0] - fwd[0] + right[0] * shift, y, route[tgt][1] - fwd[2] + right[2] * shift)
    W.wf(c + 0x00, *right)
    W.wf(c + 0x10, 0.0, 1.0, 0.0)
    W.wf(c + 0x20, *fwd)
    W.wf(c + 0x30, *pos)
    # the brain's aim: route[tgt + 4] + 1.0 m to its right of the road there
    ia = min(tgt + 4, len(route) - 1)
    d = (route[ia][0] - route[ia - 1][0], route[ia][1] - route[ia - 1][1])
    dl = math.hypot(*d)
    off = (d[1] / dl * 1.0, -d[0] / dl * 1.0)
    aim = (route[ia][0] + off[0], y, route[ia][1] + off[1])
    W.wf(c + 0x1E90, *aim)
    # the brain's local direction to its aim (what it set its speed from)
    def local(p):
        dv = (p[0] - pos[0], p[1] - pos[1], p[2] - pos[2])
        x = sum(a * b for a, b in zip(dv, right))
        z = sum(a * b for a, b in zip(dv, fwd))
        L = math.hypot(x, z)
        return x / L, z / L
    lx, lz = local(aim)
    W.wf(c + 0x7F4C, lx, 0.0, lz)
    W.wf(c + 0x7F70, kmh)
    W.wf(c + 0x7F74, 140.0)
    W.wf(c + 0x7F8C, 777.0)
    W.wf(c + 0x7F94, 0.0)
    ans, kept = W.call("cr_hp_racer", c)
    got = W.rf(c + 0x7F4C, 3)
    want_pt = trim_mirror((pos[0], pos[2]), route, tgt, (aim[0], aim[2]))
    want = local((want_pt[0], y, want_pt[1])) if want_pt else None
    return dict(ans=ans, kept=kept, got=got, want=want, was=(lx, lz), thr=W.rf(c + 0x7F8C), ped=W.rf(c + 0x7F94),
                plan=plan_mirror((pos[0], pos[2]), route, tgt),
                aim_d=math.dist((pos[0], pos[2]), (aim[0], aim[2])),
                want_d=math.dist((pos[0], pos[2]), want_pt) if want_pt else None)


def main():
    print("crdrive.dll:", drivesim2.DLL)
    W = World()
    hp = hairpin_route()
    # ---- 1 the hairpin
    rows = []
    for tgt in range(9, 16):
        r = racer_case(W, hp, tgt, 80.0)
        if r["want"]:
            ok = (r["ans"] == 1 and r["kept"] and abs(r["got"][1]) < 1e-6
                  and abs(math.hypot(r["got"][0], r["got"][2]) - 1) < 1e-4
                  and abs(r["got"][0] - r["want"][0]) < 2e-3 and abs(r["got"][2] - r["want"][1]) < 2e-3
                  and r["want_d"] < r["aim_d"])
            rows.append((tgt, ok, r))
    n_ok = sum(ok for _, ok, _ in rows)
    t0 = rows[0][2] if rows else {}
    check(f"1 the hairpin: {n_ok}/{len(rows)} trimmed positions - answer 1, direction = the mirror's nearer place "
          f"(e.g. target {rows[0][0] if rows else '-'}: aim {t0.get('aim_d', 0):.1f} m -> {t0.get('want_d') or 0:.1f} m, "
          f"x {t0.get('was', (0, 0))[0]:+.3f} -> {t0.get('got', (0, 0, 0))[0]:+.3f}), unit, y 0, registers kept",
          rows and n_ok == len(rows))
    braking = [r for _, ok, r in rows if ok]
    check(f"1 at 80 km/h into it: throttle {braking[0]['thr'] if braking else '-'} pedal "
          f"{braking[0]['ped'] if braking else 0:.0f} (the plan brakes)",
          braking and all(r["thr"] == 0.0 and r["ped"] > 0.0 for r in braking))
    slow = racer_case(W, hp, rows[0][0] if rows else 10, 20.0)
    # below the plan: no pedal; the brain's own law toward the stricter of its far and the near aim's target
    vt = lambda d: (1 - 0.75 * abs(d[0])) * 140.0
    goal = min(vt(slow["was"]), vt(slow["want"]), slow["plan"])
    want_thr = (1 - 20.0 / goal) * 2000.0
    check(f"1 at 20 km/h (under the plan {slow['plan']:.0f} km/h): no pedal ({slow['ped']:.0f}); throttle "
          f"{slow['thr']:.0f} = the brain's law toward the strictest of far aim / near aim / plan ({goal:.0f} km/h) "
          f"{want_thr:.0f}", slow["ped"] == 0.0 and abs(slow["thr"] - want_thr) < 1.0)
    # ---- 2 a straight road
    straight = [(0.0, 4.0 * i) for i in range(40)]
    r = racer_case(W, straight, 10, 120.0)
    check(f"2 a straight road: answer {r['ans']}, direction / throttle / pedal untouched",
          r["ans"] == 0 and r["kept"] and abs(r["got"][0] - r["was"][0]) < 1e-7 and r["thr"] == 777.0
          and r["ped"] == 0.0)
    # ---- 3 off the route
    r = racer_case(W, hp, rows[0][0] if rows else 10, 80.0, shift=6.0)
    check(f"3 the car 6 m off its route: answer {r['ans']}, nothing written",
          r["ans"] == 0 and abs(r["got"][0] - r["was"][0]) < 1e-7 and r["thr"] == 777.0)

    # ---- 4..6 traffic on routes the player's traffic drove
    ev = []
    for p in ROUTES:
        ev += [json.loads(l) for l in open(p, encoding="utf-8")]
    ev = [e for e in ev if e["role"] == "traffic" and e["old"]["st"] == 2 and 12 <= e["old"]["cnt"] <= 64][:120]
    joined = refused = bad = again_bad = 0
    kept_ok = True
    for e in ev:
        o = e["old"]
        pts = [tuple(p) for p in o["pts"][:o["cnt"]]]
        cnt = len(pts)
        tgt = cnt - 8
        c = CAR + 0x10000
        W.mu.mem_write(c, bytes(0x9000))
        W.route(c, pts, tgt)
        b0 = W.builds
        ans, kept = W.call("cr_hp_traffic", c)
        kept_ok &= kept and W.builds == b0 + 1
        n2, t2 = W.r32(c + 0x7F44), W.r32(c + 0x7F48)
        got = [W.rf(c + 0x1ECC + 12 * i, 3) for i in range(n2)]
        if ans != 1:
            refused += 1
            bad += (n2, t2) != (cnt, tgt) or any(math.dist(g, p) > 1e-4 for g, p in zip(got, pts))
            continue
        joined += 1
        keep = tgt - 2
        old_ok = all(math.dist(got[i], pts[keep + i]) < 1e-4 for i in range(cnt - keep))
        same_aim = math.dist(got[t2], pts[tgt]) < 1e-4
        e_ = pts[-1]
        dv = (pts[-1][0] - pts[-2][0], pts[-1][2] - pts[-2][2])
        dl = math.hypot(*dv)
        nxt = got[cnt - keep]
        past = ((nxt[0] - e_[0]) * dv[0] + (nxt[2] - e_[2]) * dv[1]) / dl
        bad += not (old_ok and same_aim and n2 > cnt - keep and past > 0.5 and math.dist(nxt, e_) <= 8.0)
        b1 = W.builds
        ans2, _ = W.call("cr_hp_traffic", c)
        again_bad += ans2 != 0 or W.builds != b1
    check(f"4 {len(ev)} recorded routes, 8 points before the end: joined {joined}, refused {refused} (left as they "
          f"were); joins with every old point from target - 2 kept, the new ones past the old end (<= 8 m), the same "
          f"point driven to: {joined - (bad if joined else 0)} of {joined}; bad {bad}",
          len(ev) >= 50 and joined >= 0.8 * len(ev) and bad == 0)
    check(f"5 the same car again at once: answer 0, the builder not called ({again_bad} wrong)", again_bad == 0)
    c = CAR + 0x10000
    pts = [tuple(p) for p in ev[0]["old"]["pts"][:ev[0]["old"]["cnt"]]]
    W.mu.mem_write(c, bytes(0x9000))
    W.route(c, pts, 2)
    b0 = W.builds
    ans, kept = W.call("cr_hp_traffic", c)
    check(f"6 more than 8 points left: answer {ans}, the builder never called, the route untouched",
          ans == 0 and W.builds == b0 and W.r32(c + 0x7F44) == len(pts) and W.r32(c + 0x7F48) == 2)
    check("7 esp / ebx / esi / edi / ebp kept across every call (and one builder call per early renewal)", kept_ok)
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
