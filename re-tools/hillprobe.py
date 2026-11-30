r"""hillprobe.py - READ-ONLY: how strongly gravity pulls the player's car on a slope (2026-11-22, the player: on a
steep mountain side, off the gas the car "stops normally, not fast like real life", and rolls back slowly).

Logs the player's car ~50 Hz: speed along its nose (body velocity +0xc20 . forward +0x20), slope (forward y +0x24 =
sin pitch), brake pedal +0x7f94, throttle +0x7f8c, engine force F +0x7f80, Bullet car +0x8040. Then fits, over the
samples with NO gas and NO brake on a slope, measured acceleration = alpha x (the stock pull: -g sin(pitch) - damping
0.105 v). alpha ~ 1: full gravity; alpha ~ punch k: crdrive's hill_back + drag_back give (1 - k) of it back.

    hillprobe.py <out.csv> [seconds, default 240] [gravity, default 9.81]"""
import math
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid  # noqa: E402

PLAYER = 0x012D0C88
C_FWD, C_PATH, C_VEL = 0x20, 0x8C8, 0xC20
C_F, C_THROTTLE, C_PEDAL, C_PHYSICS = 0x7F80, 0x7F8C, 0x7F94, 0x8040
DAMP = 0.105  # coast-down 2026-11-01: speed -10 %/s = linear damping


def main():
    out = sys.argv[1]
    secs = float(sys.argv[2]) if len(sys.argv) > 2 else 240.0
    g = float(sys.argv[3]) if len(sys.argv) > 3 else 9.81
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    f1 = lambda a: struct.unpack("<f", p.read(a, 4))[0]
    rows = []
    t0 = time.perf_counter()
    last_car, model = 0, "?"
    while time.perf_counter() - t0 < secs:
        t = time.perf_counter() - t0
        try:
            car = p.u32(PLAYER)
            if not car:
                time.sleep(0.02)
                continue
            if car != last_car:
                model = p.read(car + C_PATH, 40).split(b"\0")[0].decode("latin-1")
                last_car = car
            v, fw = f3(car + C_VEL), f3(car + C_FWD)
            vf = sum(a * b for a, b in zip(v, fw))
            rows.append((t, vf, fw[1], f1(car + C_PEDAL), f1(car + C_THROTTLE), f1(car + C_F), p.u32(car + C_PHYSICS),
                         model))
        except OSError:
            pass
        time.sleep(0.02)
    with open(out, "w") as f:
        f.write("t,v_fwd_ms,slope,pedal,throttle,F,physics,model\n")
        for r in rows:
            f.write(",".join(f"{x:.4f}" if isinstance(x, float) else str(x) for x in r) + "\n")
    analyse(rows, g)


def analyse(rows, g):
    # acceleration by a central difference over ~0.2 s
    pts = []
    for i in range(len(rows)):
        j0, j1 = i, i
        while j0 > 0 and rows[i][0] - rows[j0][0] < 0.1:
            j0 -= 1
        while j1 < len(rows) - 1 and rows[j1][0] - rows[i][0] < 0.1:
            j1 += 1
        dt = rows[j1][0] - rows[j0][0]
        if dt < 0.12:
            continue
        # no gas = the engine force F fully decayed (the throttle field +0x7f8c reads 0 for the player even on the
        # gas - live 2026-11-22, as coastdown.py found), no brake pedal, a Bullet car
        coasting = all(rows[k][3] <= 0 and rows[k][5] <= 1.0 and rows[k][6] == 1 for k in range(j0, j1 + 1))
        t, vf, s = rows[i][0], rows[i][1], rows[i][2]
        if not coasting or abs(s) < 0.08:
            continue
        a = (rows[j1][1] - rows[j0][1]) / dt
        stock = -g * s - DAMP * vf
        pts.append((t, vf, s, a, stock, rows[i][7]))
    print(f"{len(rows)} samples, {len(pts)} with no gas (F = 0), no brake, on a slope steeper than 4.6 deg")
    for name, sel in (("rolling FORWARD (nose first)", lambda q: q[1] > 0.5),
                      ("rolling BACK (tail first)", lambda q: q[1] < -0.5),
                      ("all", lambda q: abs(q[1]) > 0.5)):
        q = [x for x in pts if sel(x)]
        if len(q) < 5:
            print(f"  {name}: too few samples ({len(q)})")
            continue
        alpha = sum(x[3] * x[4] for x in q) / sum(x[4] * x[4] for x in q)
        deg = [math.degrees(math.asin(max(-1, min(1, x[2])))) for x in q]
        print(f"  {name}: {len(q)} samples, slope {min(deg):+.0f}..{max(deg):+.0f} deg, speed "
              f"{min(x[1] for x in q) * 3.6:+.0f}..{max(x[1] for x in q) * 3.6:+.0f} km/h -> the car feels "
              f"{alpha:.2f} x the real pull (1.00 = full gravity)")
    if pts:
        print("  cars: " + ", ".join(sorted({x[5] for x in pts})))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--analyse":
        import csv
        rr = [(float(r["t"]), float(r["v_fwd_ms"]), float(r["slope"]), float(r["pedal"]), float(r["throttle"]),
               float(r["F"]), int(r["physics"]), r["model"]) for r in csv.DictReader(open(sys.argv[2]))]
        analyse(rr, float(sys.argv[3]) if len(sys.argv) > 3 else 9.81)
    else:
        main()
