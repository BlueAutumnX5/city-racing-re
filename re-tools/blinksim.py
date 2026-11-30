r"""blinksim.py - Milestone 3 #9 (player 2026-11-05): AI turn signals from the ROUTE, not the wheel angle.

The player: "find the AI path finding logic: if it goes into a left intersection it turns the signal on
first, then when it has made it onto that road it turns the light off". This is the REFERENCE model of
crdrive's cr_lamps decision (rust/crdrive/src/lamps.rs mirrors it), checked on REAL traffic routes: the
game's own route builder 0x004315e0 runs in Unicorn on the live GlobalRoute.dat (trafficsim), a car is
driven along each route, and every junction it crosses is scored:
    turn > 30 deg at a junction  -> the right side must blink, starting 20..45 m before, ending soon after
    straight through a junction  -> no blink
    a bend with no junction      -> no blink
Junction = a driving-line cell (kind 3/4) with >= 3 same-kind 8-neighbours (the game's own degree rule):
500 such blobs on the map, 499 with >= 3 roads leaving (450 T, 49 X), 1 bend artefact (2026-11-05 survey).
Route points are the cells' snapped positions, up to 5.7 m off the cell centre (12.5 % round to a
neighbour), so a point is "at a junction" when any cell within +-2 of its rounded cell is one.

USAGE  blinksim.py [--n 200] [--png out.png] [--fixtures out.txt]
"""
import math
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import racesim
import trafficsim

# ---- the decision (mirrored 1:1 in lamps.rs) ----
# v2 (first run: 0/59 - the route builder SMOOTHS corners and a +-2 cell window flagged ~10 points around
# every crossing, so the curve points behind a finished turn read as the opposite turn): the car signals the
# FIRST place ahead where the route leaves its heading (a short chord > 40 deg, < 20 deg to keep a side),
# and only if junction cells (+-1) sit around that bend; a bend with no junction ends the search (a curve).
LOOK_S, LOOK_MIN, LOOK_MAX = 3.0, 20.0, 45.0     # look ahead 3 s of driving, 20..45 m
CHORD = 2                                        # the route's direction at k: P[k] -> P[k + 2] (~8 m)
TAN_ON, TAN_OFF = math.tan(math.radians(40)), math.tan(math.radians(20))
TAN_BEND = math.tan(math.radians(20))            # where the bend starts (for the junction check)
HOLD_OFF_MS = 300
PERIOD_MS, ON_MS = 700, 350                      # 86 flashes a minute (rule: 60..120), half on
WIN = 1                                          # junction cells within +-1 of a route point's cell
BEND_PTS = 4                                     # ... and within 4 route points (~16 m) of where the bend starts


def is_junction(kinds, x, z, win=WIN):
    c = math.floor((x + 1198.0) / 4.0 + 0.5)
    r = math.floor((1198.0 - z) / 4.0 + 0.5)
    for rr in range(r - win, r + win + 1):
        for cc in range(c - win, c + win + 1):
            if 1 <= rr < 599 and 1 <= cc < 599:
                k = kinds[rr * 600 + cc]
                if k in (3, 4):
                    n = 0
                    for dr in (-1, 0, 1):
                        for dc in (-1, 0, 1):
                            if (dr or dc) and kinds[(rr + dr) * 600 + cc + dc] == k:
                                n += 1
                    if n >= 3:
                        return True
    return False


def decide(kinds, pts, idx, pos, fwd, right, v_ms, cur):
    """-> -1 left / +1 right / 0: the side this car should signal now. pts = [(x, z)], idx = the route
    point it is driving to, pos/fwd/right = its xz position and unit axes, cur = what it signals now
    (hysteresis: keeping a side needs only 15 deg, starting one 30)."""
    n = len(pts)
    if n < 3 or idx >= n - 1:
        return 0
    look = min(max(LOOK_S * v_ms, LOOK_MIN), LOOK_MAX)
    ahead = math.hypot(pts[idx][0] - pos[0], pts[idx][1] - pos[1])
    bend = -1                                    # the first point where the route starts to leave the heading
    k = idx
    while k < n - 1:
        if k > idx:
            ahead += math.hypot(pts[k][0] - pts[k - 1][0], pts[k][1] - pts[k - 1][1])
            if ahead > look:
                break
        m = min(k + CHORD, n - 1)
        dx, dz = pts[m][0] - pts[k][0], pts[m][1] - pts[k][1]
        lx = dx * right[0] + dz * right[1]
        lz = dx * fwd[0] + dz * fwd[1]
        if bend < 0 and (abs(lx) > TAN_BEND * max(lz, 0.0) or lz <= 0):
            bend = k
        side = 1 if lx > 0 else -1
        tan = TAN_OFF if side == cur else TAN_ON
        if abs(lx) > tan * max(lz, 0.0) or lz <= 0:
            # the junction must sit at the bend's start: a junction turn reaches 40 deg within a few points,
            # a long curve leading INTO a junction 40 m on must not borrow it (route 175: a 5 m blip)
            b0 = bend if bend >= 0 else k
            lo, hi = max(0, b0 - 1), min(n - 1, min(k, b0 + BEND_PTS) + 1)
            if any(is_junction(kinds, *pts[j]) for j in range(lo, hi + 1)):
                return side
            return 0                             # the first turn ahead is a plain bend: no signal
        k += 1
    return 0


class Blinker:
    """per car: the side it signals, when that started (blink phase) and when it last wanted it"""
    def __init__(self):
        self.side, self.start, self.last = 0, 0, 0

    def update(self, want, now):
        if want:
            if want != self.side:
                self.side, self.start = want, now
            self.last = now
        elif self.side and now - self.last > HOLD_OFF_MS:
            self.side = 0
        return self.side

    def lit(self, now):
        return self.side != 0 and (now - self.start) % PERIOD_MS < ON_MS


# ---- driving a car along a route ----
def drive(kinds, pts, v_kmh=50.0, step=0.5, look=6.0):
    """pure pursuit along the polyline: the car's heading is the direction to the point `look` m ahead.
    Yields (s, pos, fwd, idx, decision) every `step` m."""
    v = v_kmh / 3.6
    cum = [0.0]
    for a, b in zip(pts, pts[1:]):
        cum.append(cum[-1] + math.hypot(b[0] - a[0], b[1] - a[1]))
    total = cum[-1]

    def at(s):
        s = min(max(s, 0.0), total)
        i = max(0, min(len(pts) - 2, next((j for j in range(len(cum) - 1) if cum[j + 1] >= s), len(pts) - 2)))
        t = (s - cum[i]) / max(cum[i + 1] - cum[i], 1e-6)
        return (pts[i][0] + t * (pts[i + 1][0] - pts[i][0]), pts[i][1] + t * (pts[i + 1][1] - pts[i][1])), i

    bl, s, now = Blinker(), 0.0, 0
    while s < total - look:
        pos, i = at(s)
        aim, _ = at(s + look)
        fx, fz = aim[0] - pos[0], aim[1] - pos[1]
        l = math.hypot(fx, fz) or 1.0
        fwd = (fx / l, fz / l)
        right = (fwd[1], -fwd[0])          # local +x = the car's right (x right, z forward, left-handed)
        idx = i + 1                        # the point it drives to
        want = decide(kinds, pts, idx, pos, fwd, right, v, bl.side)
        yield s, pos, fwd, idx, bl.update(want, now)
        s += step
        now += int(step / v * 1000)


def heading(a, b):
    return math.atan2(b[0] - a[0], b[1] - a[1])         # 0 = +z, +90 deg = +x (to the right)


def wrap_deg(r):
    return math.degrees((r + math.pi) % (2 * math.pi) - math.pi)


def events(kinds, pts):
    """ground truth from the route's own shape -> [(kind, apex index, signed deg; + = right)]:
    'turn' = > 45 deg at a junction (must blink that side), 'bend' = > 45 deg with no junction (no blink),
    'straight' = a junction crossed within 15 deg (no blink)"""
    n, out = len(pts), []
    tr = [wrap_deg(heading(pts[k], pts[k + 3]) - heading(pts[k - 3], pts[k])) if 3 <= k < n - 3 else 0.0
          for k in range(n)]
    k, used = 3, set()
    while k < n - 3:
        if abs(tr[k]) > 20:
            s = k
            while k + 1 < n - 3 and abs(tr[k + 1]) > 20 and (tr[k + 1] > 0) == (tr[s] > 0):
                k += 1
            e = k
            tot = wrap_deg(heading(pts[e], pts[e + 3]) - heading(pts[s - 3], pts[s]))
            if abs(tot) > 45:
                j = any(is_junction(kinds, *pts[i]) for i in range(max(0, s - 1), min(n, e + 2)))
                out.append(("turn" if j else "bend", (s + e) // 2, tot))
                used.update(range(s - 3, e + 4))
        k += 1
    k = 3
    while k < n - 3:
        if is_junction(kinds, *pts[k]) and k not in used:
            s = k
            while k + 1 < n - 3 and is_junction(kinds, *pts[k + 1]) and k + 1 not in used:
                k += 1
            tot = wrap_deg(heading(pts[k], pts[k + 3]) - heading(pts[s - 3], pts[s]))
            if abs(tot) < 15:
                out.append(("straight", (s + k) // 2, tot))
        k += 1
    return sorted(out, key=lambda e: e[1])


def main():
    n = int(sys.argv[sys.argv.index("--n") + 1]) if "--n" in sys.argv else 200
    names = ["slack", "view"]
    sim = racesim.Sim(names)
    kinds = sim.kinds
    rng = random.Random(11)
    score = {k: [0, 0] for k in ("turn", "bend", "straight")}
    lead, tail, bad = [], [], []
    routes = []
    for t in range(n):
        ok, cnt, why = trafficsim.route(sim, rng.choice(sim.k3), "traffic", rng.getrandbits(32))
        if not ok or cnt < 8:
            continue
        raw = sim.mu.mem_read(trafficsim.PATH_BUF, 12 * cnt)
        pts = [(struct.unpack_from("<f", raw, 12 * i)[0], struct.unpack_from("<f", raw, 12 * i + 8)[0])
               for i in range(cnt)]
        routes.append(pts)
        trace = list(drive(kinds, pts))
        cum = [0.0]
        for a, b in zip(pts, pts[1:]):
            cum.append(cum[-1] + math.hypot(b[0] - a[0], b[1] - a[1]))
        ev = events(kinds, pts)
        for kind, ai, deg in ev:
            sa = cum[ai]
            # judge each event alone: skip it if another event is within 50 m (their signals overlap), a
            # no-signal event 60 m before a turn (the turn's signal starts up to 45 m early - correctly), or
            # one near the route's end (a turn in its last points is not in `events` but is signalled)
            if any(abs(cum[o[1]] - sa) < 50 for o in ev if o[1] != ai):
                continue
            if kind != "turn" and any(o[0] == "turn" and 0 < cum[o[1]] - sa < 60 for o in ev):
                continue
            if cum[-1] - sa < 60:
                continue
            lo, hi = (sa - 50, sa + 20) if kind == "turn" else (sa - 25, sa + 10)
            near = [(s, side) for s, _, _, _, side in trace if lo <= s <= hi]
            if not near or near[0][0] > lo + 5 or near[-1][0] < hi - 5:
                continue                   # the route starts/ends too close to judge
            sides = {side for _, side in near if side}
            if kind == "turn":
                # back-to-back turns (left, 50 m, right) correctly hand over right after the first apex,
                # so only the approach + the corner itself must show this side alone
                want = 1 if deg > 0 else -1
                on = [s for s, side in near if side == want]
                core = {side for s, side in near if sa - 20 <= s <= sa + 3 and side}
                good = bool(on) and on[0] <= sa - 15 and core == {want}
                if good:
                    lead.append(sa - on[0]); tail.append(on[-1] - sa)
            else:
                good = not sides
            score[kind][0 if good else 1] += 1
            if not good:
                bad.append((t, kind, ai, round(deg), sorted(sides)))
    pct = lambda a, b: f"{a}/{a + b} ({100 * a / max(a + b, 1):.0f} %)"
    print(f"{len(routes)} real traffic routes (game route builder, live map)")
    print(f"  turn > 45 deg at a junction -> that side only:  {pct(*score['turn'])}")
    print(f"  bend > 45 deg, no junction  -> no signal:       {pct(*score['bend'])}")
    print(f"  straight through a junction -> no signal:       {pct(*score['straight'])}")
    if lead:
        lead.sort(); tail.sort()
        print(f"  signal starts before the turn's apex: median {lead[len(lead) // 2]:.0f} m "
              f"(min {lead[0]:.0f}, max {lead[-1]:.0f}); ends after it: median {tail[len(tail) // 2]:.0f} m "
              f"(max {tail[-1]:.0f})")
    for b in bad[:12]:
        print("  MISS route", b)
    if "--png" in sys.argv:
        draw(kinds, routes[:12], sys.argv[sys.argv.index("--png") + 1])
    if "--fixtures" in sys.argv:
        dump_fixtures(kinds, routes[:6], sys.argv[sys.argv.index("--fixtures") + 1])
    return 0 if not bad else 1


def draw(kinds, routes, path):
    from PIL import Image, ImageDraw
    img = Image.new("RGB", (600, 600), (25, 25, 25))
    px = img.load()
    for i, k in enumerate(kinds):
        if k >= 2:
            px[i % 600, i // 600] = {2: (60, 60, 60), 3: (120, 110, 40), 4: (120, 80, 30)}.get(k, (60, 60, 60))
    big = img.resize((1800, 1800), Image.NEAREST)
    d = ImageDraw.Draw(big)
    tocell = lambda p: ((p[0] + 1198) / 4 * 3 + 1.5, (1198 - p[1]) / 4 * 3 + 1.5)
    for pts in routes:
        for s, pos, fwd, idx, side in drive(kinds, pts):
            x, y = tocell(pos)
            col = {0: (200, 200, 200), -1: (60, 140, 255), 1: (255, 60, 200)}[side]
            d.ellipse((x - 2, y - 2, x + 2, y + 2), fill=col)
    big.save(path)
    print("  map:", path, "(grey = no signal, blue = LEFT, pink = RIGHT)")


def dump_fixtures(kinds, routes, path):
    """routes + the reference decisions, for lamps.rs's tests (Rust must decide exactly the same)"""
    with open(path, "w") as f:
        for pts in routes:
            f.write("route " + " ".join(f"{x:.3f},{z:.3f}" for x, z in pts) + "\n")
            for s, pos, fwd, idx, side in drive(kinds, pts, step=2.0):
                f.write(f"step {pos[0]:.4f} {pos[1]:.4f} {fwd[0]:.6f} {fwd[1]:.6f} {idx} "
                        f"{decide(kinds, pts, idx, pos, fwd, (fwd[1], -fwd[0]), 50 / 3.6, 0)}\n")
    print("  fixtures:", path)


if __name__ == "__main__":
    sys.exit(main())
