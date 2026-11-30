r"""tfence.py - LIVE test of tool 4's F (bridge <-> fence) on the SCRATCH COPY EditorTest, with one of the player's fence bridges
(Data/Static/Custom/Bridges~Type-02~S130@100_100_24.obj in part 15_12). Read from the game's object manager:
  type (+0x9D0): 0x80 bridge -> 0x10 static after F; the collision body (+0xC0C) with the camera close, before and after;
  Ctrl+Z / Ctrl+Y; Ctrl+S, then a restart: the saved object is still the fence. Pictures f1..f4."""
import os
import struct
import sys
import time

sys.argv = sys.argv[:1]
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-flatten\livetest")
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T
T.OUT = os.path.dirname(os.path.abspath(__file__))
MGR = 0x026B1AA0
WANT = "Bridges~Type-02~S130@100_100_24"


def objects(g):
    out = []
    n = g.u(MGR + 0x5000)
    for i in range(min(n, 0x1400)):
        o = g.u(MGR + 4 * i)
        if not o:
            continue
        name = g.rd(o + 0x8C8, 200).split(b"\0")[0].decode("latin1", "replace")
        if WANT in name:
            pos = struct.unpack("<3f", g.rd(o + 0x30, 12))
            out.append((o, name, g.u(o + 0x9D0), g.u(o + 0xC0C), pos))
    return out


def start():
    g = T.Game()
    for _ in range(240):
        if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
            break
        time.sleep(0.5)
    time.sleep(8.0)
    g.front()
    return g


def main():
    B.MODE = "new"
    B.setup()
    g = start()
    try:
        g.press(104)                                         # tool 4
        time.sleep(0.5)
        found = objects(g)
        TB.say(f"   in the manager: {[(hex(o), n.rsplit('/', 1)[-1], hex(t), hex(b), tuple(round(v, 1) for v in p)) for o, n, t, b, p in found]}")
        TB.check("the fence bridge is in the object manager as a BRIDGE (0x80)", bool(found) and found[0][2] == 0x80)
        if not found:
            return
        o, name, t, body, (x, y, z) = found[0]
        B2.aim_at(g, x, z, alt=12.0, y_target=y)
        time.sleep(1.5)
        g.shot("f1_bridge.png")
        body0 = objects(g)[0][3]
        B2.centre_click(g)                                   # select it
        time.sleep(0.8)
        g.press(1000 + 0x46)                                 # F
        time.sleep(2.0)
        after = objects(g)
        g.shot("f2_fence.png")
        TB.say(f"   after F: {[(n.rsplit('/', 1)[-1], hex(t), hex(b)) for _, n, t, b, _ in after]}")
        fence = [a for a in after if a[1].endswith("=fence.obj")]
        TB.check("F made it a fence: the object now uses the =fence copy, type BUILDING (0x100)", len(fence) == 1 and fence[0][2] == 0x100)
        TB.check("no bridge copy of it is left in the manager", not [a for a in after if not a[1].endswith("=fence.obj")])
        time.sleep(2.0)
        body1 = objects(g)[0][3] if objects(g) else 0
        TB.say(f"   collision body with the camera 12 m over it: bridge {body0:#x}, fence {body1:#x}")
        TB.check("the fence has a collision body like the bridge had", (body0 != 0) == (body1 != 0) and body1 != 0)
        g.tap(0x5A, 0x11)                                    # Ctrl+Z
        time.sleep(1.5)
        z1 = objects(g)
        TB.check("Ctrl+Z: a bridge again (0x80)", bool(z1) and z1[0][2] == 0x80 and not z1[0][1].endswith("=fence.obj"))
        g.tap(0x59, 0x11)                                    # Ctrl+Y
        time.sleep(1.5)
        y1 = objects(g)
        TB.check("Ctrl+Y: the fence again (0x100)", bool(y1) and y1[0][2] == 0x100)
        g.tap(0x53, 0x11)                                    # Ctrl+S
        time.sleep(10.0)
        g.shot("f3_saved.png")
    finally:
        g.end()
    g = start()
    try:
        r = objects(g)
        TB.say(f"   after a restart: {[(n.rsplit('/', 1)[-1], hex(t)) for _, n, t, _, _ in r]}")
        TB.check("after save + restart the object loads as the fence (0x100)", bool(r) and r[0][2] == 0x100 and r[0][1].endswith("=fence.obj"))
        if r:
            B2.aim_at(g, r[0][4][0], r[0][4][2], alt=12.0, y_target=r[0][4][1])
            time.sleep(1.5)
            g.shot("f4_reloaded.png")
    finally:
        g.end()
    print(f"{sum(T.OK)}/{len(T.OK)}")


if __name__ == "__main__":
    main()
