r"""drivelog.py - READ-ONLY drive recorder for a running game.exe (2026-11-16, the player's idea: "a profile where you
will know when I am pressing gas/brake/left/right, and the vehicle speed, and the traffic reactions on that").
Opens the process with VM_READ only: it cannot change anything.

Ten times a second: your car (position, height, speed, heading, throttle / brake pedal / steering / handbrake as the
game holds them), and every car within 150 m (role, position, speed, heading) with what Smart traffic / the racers
decided (crdrive's drive-log table, racemod TD_TABLE: moving over for a fast car, bracing, going round, holding,
escaping; its sideways target, gap, the fast car it acted on, when that car reaches it and where it passes).
The 0 KEY (top row) = a bookmark ("that was wrong!"): press it the moment something looks off (was Scroll Lock until
2026-11-20). The 9 KEY (2026-11-29) = "traffic made way for me though I was far off to the side" ("mark9": true).
Writes investigations\drivelogs\drivelog_<date>_<time>.jsonl; re-tools\drivelog_report.py reads it.

USAGE  py re-tools\drivelog.py [minutes]        (default 15; it also stops when the game exits)
"""
import ctypes
import json
import math
import os
import struct
import sys
import time

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, HERE)
import racemod  # noqa: E402
from livewatch import Proc, find_pid  # noqa: E402

PLAYER = 0x012D0C88
MGR = 0x02649368
CL_LIST = 0x02711000 + 0x153000
POS, FWD, SPEED_KMH, ROLE = 0xA18, 0x20, 0x7F70, 0xC8C
THROTTLE, PEDAL, HANDBRAKE, STEER = 0x7F8C, 0x7F94, 0x7F98, 0x7FA0
ROLES = {0: "you", 1: "racer", 2: "police", 3: "traffic"}
ACT_TABLE = 0x005903C0
VK_MARK = 0x30          # the top-row 0 key (2026-11-20: the player's laptop has no numpad; Scroll Lock was awkward). Free in
                        # the RE game: its 10 action keys (0x005903c0) are arrows Space C B R I Tab, its key switches
                        # 0x00456795 / 0x004569f9 use no digit, our extras X Z H G C.
VK_MARK9 = 0x39         # 2026-11-29 player: the top-row 9 = "traffic made way for me though I was far off to the side"
                        # (at middle-high speed). Free in the RE game too (Game.ini [Controls] = arrows + defaults)
VK_MARK8 = 0x38         # 2026-11-29 player: the top-row 8 = "a traffic JAM here" (cars piling up at a junction)
_mark_down = {VK_MARK: False, VK_MARK9: False, VK_MARK8: False}


def mark_pressed(vk=VK_MARK):
    """one bookmark per press: the 'pressed since' bit (another program may take it) OR the key seen going down"""
    s = user32.GetAsyncKeyState(vk) & 0xFFFF
    down = bool(s & 0x8000)
    hit = bool(s & 1) or (down and not _mark_down[vk])
    _mark_down[vk] = down
    return hit
user32 = ctypes.WinDLL("user32")


def car_state(p, c):
    x, y, z = struct.unpack("<3f", p.read(c + POS, 12))
    fx, _, fz = struct.unpack("<3f", p.read(c + FWD, 12))
    v = struct.unpack("<f", p.read(c + SPEED_KMH, 4))[0]
    return x, y, z, fx, fz, v


def main():
    minutes = float(sys.argv[1]) if len(sys.argv) > 1 else 15.0
    pid = find_pid()
    if not pid:
        print("game.exe is not running - start the game first")
        return 1
    p = Proc(pid)
    out_dir = os.path.join(HERE, "investigations", "drivelogs")
    os.makedirs(out_dir, exist_ok=True)
    path = os.path.join(out_dir, time.strftime("drivelog_%Y%m%d_%H%M%S.jsonl"))
    print(f"recording to {path}\nthe 0 KEY = bookmark, the 9 KEY = 'made way though I was off to the side', the 8 KEY = "
          f"'traffic jam here'. Ctrl+C or quitting the game stops it.", flush=True)
    mark_pressed()                                           # clear the 'pressed since' bits
    mark_pressed(VK_MARK9)
    mark_pressed(VK_MARK8)
    # YOUR keys (2026-11-22: the throttle / pedal fields read 0 for the player while driving): the game's action table
    # 0x005903c0 (flag pointer, key) x 10 - Act01 up, Act02 down, Act03 left, Act04 right, Act05 handbrake (Space)
    act = [p.u32(ACT_TABLE + 8 * i) for i in range(5)]
    t0 = time.time()
    marks = samples = 0
    with open(path, "w", encoding="utf-8") as f:
        try:
            while p.alive() and time.time() - t0 < minutes * 60:
                time.sleep(0.1)
                try:
                    me = p.u32(PLAYER)
                    if not me:
                        continue
                    mx, my, mz, mfx, mfz, mv = car_state(p, me)
                    thr, ped = struct.unpack("<f", p.read(me + THROTTLE, 4))[0], struct.unpack("<f", p.read(me + PEDAL, 4))[0]
                    keys = "".join(k if a and p.u32(a) else "." for k, a in zip("UDLRH", act))
                    steer = struct.unpack("<f", p.read(me + STEER, 4))[0]
                    hb = p.u32(me + HANDBRAKE)
                    # the decision table: car -> entry
                    raw = p.read(racemod.TD_TABLE, racemod.TD_SLOTS * racemod.TD_ENTRY)
                    td = {}
                    for k in range(racemod.TD_SLOTS):
                        e = struct.unpack_from("<IIIffIff", raw, 32 * k)
                        if e[0]:
                            td[e[0]] = e
                    n = p.u32(MGR + 0x128)
                    lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
                    cars = []
                    for i in range(min(n, 1024)):
                        c = p.u32(lst + 4 * i)
                        if not c or c == me:
                            continue
                        x, y, z, fx, fz, v = car_state(p, c)
                        if math.hypot(x - mx, z - mz) > 150.0:
                            continue
                        rec = {"id": c, "role": ROLES.get(p.u32(c + ROLE) & 0xFF, "?"), "x": round(x, 2), "z": round(z, 2),
                               "y": round(y, 2), "v": round(v, 1), "f": [round(fx, 3), round(fz, 3)]}
                        # its AI state [car+0x1e74] and the remembered one [+0x1e78] (2 patrol/traffic, 3 racer, 4 chase,
                        # 5 stuck/unstick, 1 waiting) - 2026-11-29: a cop "chased" the player with no lightbar / siren
                        st, pst = struct.unpack("<II", p.read(c + 0x1E74, 8))
                        rec["st"], rec["pst"] = st, pst
                        e = td.get(c)
                        if e:
                            rec["td"] = {"ms": e[1], "flags": e[2], "off": round(e[3], 2), "gap": round(e[4], 1),
                                         "threat": e[5], "tt": round(e[6], 2), "tl": round(e[7], 2)}
                        cars.append(rec)
                    mark = mark_pressed()
                    mark9 = mark_pressed(VK_MARK9)
                    mark8 = mark_pressed(VK_MARK8)
                    marks += mark + mark9 + mark8
                    rec = {"t": round(time.time() - t0, 2), "mark": mark,
                           "you": {"id": me, "x": round(mx, 2), "z": round(mz, 2), "y": round(my, 2),
                                   "v": round(mv, 1), "f": [round(mfx, 3), round(mfz, 3)],
                                   "thr": round(thr, 0), "ped": round(ped, 0), "steer": round(steer, 3),
                                   "hb": hb, "keys": keys},
                           "cars": cars}
                    if mark9:
                        rec["mark9"] = True                  # only when pressed (older logs have no such field)
                    if mark8:
                        rec["mark8"] = True                  # a traffic jam here
                        print(f"  bookmark (8: traffic jam) at {time.time() - t0:.1f} s", flush=True)
                    f.write(json.dumps(rec) + "\n")
                    samples += 1
                    if mark:
                        print(f"  bookmark (0) at {time.time() - t0:.1f} s", flush=True)
                    if mark9:
                        print(f"  bookmark (9: made way though I was off to the side) at {time.time() - t0:.1f} s",
                              flush=True)
                except OSError:
                    continue
        except KeyboardInterrupt:
            pass
    print(f"stopped: {samples} samples, {marks} bookmarks -> {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
