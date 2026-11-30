r"""tbrush.py - LIVE test of the #4 road brushes (tool 5, V: Road look / Road opacity / Road tint) and the tool 1 stripe types
(player 2026-11-27, modal: Look brush on any road, Opacity brush, Preset tints, Stripe tool + automatic stripes ON), on the
SCRATCH COPY D:\Projects Overflow\City Racing EditorTest (tbed.py setup makes it; never the player's Editor copy).
    py tbrush.py        takes the foreground about 4 minutes; the RE game must be closed
In the game (read from its memory: every road edit has the game build a NEW vertex buffer, so a changed buffer pointer = the
stroke / undo / redo really reached the part; stripes also change the lane paint's vertex count):
  L  the player's placed dirt road at (1020, 350): Road look, X (asphalt), a stroke; Ctrl+Z, Ctrl+Y          (kept)
  O  the same road at (986, 347): Road opacity, Z (worn 30 %), a stroke                                       (kept)
  U  the same road at (1003, 348): Road tint, Red clay at 100 %, a stroke, then Ctrl+Z                        (undone)
  S  the shipped asphalt at (178, -402), brush 20: Road look Z (dirt: the mask), then Road tint Red clay      (kept)
  W  tool 1: a dirt road (287, -150) -> (330, -132), then a white SOLID stripe down its middle; Ctrl+Z, Ctrl+Y
  Y  a yellow DASHED stripe 2 m to one side of it
  R  Ctrl+S, a restart: the lane paint vertex count is what was saved
The saved world is then compared with the player's (cargo brushaudit), which checks the vertex values themselves.
Pictures + tbrush.txt next to this script."""
import os
import struct
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv = sys.argv[:1]
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-flatten\livetest")
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T
T.OUT = HERE
LOG = TB.LOG

PA, PO, PU = (1020.0, 350.0), (986.0, 347.0), (1003.0, 348.0)
SHIP = (178.0, -402.0)
RA, RB = (287.0, -150.0), (330.0, -132.0)
ROADS, PAINT = 0x2C4, 0x2DC
VK_LB, VK_RB = 0xDB, 0xDD
KEY_U = 1000 + 0x55
KEY_V = 1000 + 0x56


def part_of(x, z):
    return int((x + 1200) // 120), int((1200 - z) // 120)


def vb(g, spot, layer=ROADS):
    p = B2.part_ptr(g, *part_of(*spot))
    return g.u(p + layer + 8) if p else 0


def nverts(g, spot, layer=ROADS):
    p = B2.part_ptr(g, *part_of(*spot))
    return g.u(p + layer + 16) if p else -1


def raw_buttons(g):
    base = g.module("crworld.dll")
    a = base + T.export_rva(os.path.join(T.DST, "crworld.dll"), "CW_UI")
    n = int(struct.unpack("<f", g.rd(a, 4))[0])
    v = struct.unpack(f"<{n * 5}f", g.rd(a + 4, n * 20))
    return [int(round(v[k * 5 + 4])) for k in range(n)]


def has(g, code):
    return any(abs(c) == code for c in raw_buttons(g))


def lit(g, code):
    return any(c == -code for c in raw_buttons(g))


def stroke(g, dx=60):
    cx, cy, w, h = g.client()
    g.move(w // 2 - dx, h // 2)
    T.U.mouse_event(2, 0, 0, 0, 0)
    for k in range(12):
        time.sleep(0.06)
        T.U.SetCursorPos(cx + w // 2 - dx + 10 * (k + 1), cy + h // 2)
    time.sleep(0.3)
    T.U.mouse_event(4, 0, 0, 0, 0)
    time.sleep(2.0)


def brush_at(g, spot, alt=20.0):
    B2.aim_at(g, spot[0], spot[1], alt=alt)
    before = vb(g, spot)
    stroke(g)
    return before, vb(g, spot)


def look_over(g, spot, alt, name):
    B2.aim_at(g, spot[0], spot[1], alt=alt)
    time.sleep(1.0)
    g.shot(name)


def undo(g):
    g.tap(0x5A, 0x11)
    time.sleep(2.0)


def redo(g):
    g.tap(0x59, 0x11)
    time.sleep(2.0)


def two_clicks(g, a, b):
    H = B.heights(g)
    for p in (a, b):
        B2.aim_at(g, p[0], p[1], alt=20.0, y_target=B.ground(H, p[0], p[1]) + 0.15)
        B2.centre_click(g)
        time.sleep(1.0)
    g.tap(0x0D)                                          # Enter
    time.sleep(2.5)


def start():
    g = T.Game()
    for _ in range(240):
        if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
            break
        time.sleep(0.5)
    time.sleep(8.0)
    if not g.front():
        g.front()
    return g


def main():
    B.MODE = "new"
    B.setup()
    TB.say("=== tbrush (road brushes + stripes) ===")
    mid = (PU[0], PU[1])
    g = start()
    try:
        TB.check("the editor started", bool(g.u(B.SHAPE_AT)))
        look_over(g, mid, 32.0, "b0_placed_before.png")
        look_over(g, SHIP, 32.0, "b0_shipped_before.png")

        # ---- tool 5, brush 6 m
        g.press(105)
        time.sleep(0.6)
        TB.check("tool 5 has the brush-mode button (V)", has(g, KEY_V))
        TB.check("   ... and it starts on Ground (not lit)", not lit(g, KEY_V))
        for _ in range(3):
            g.tap(VK_LB)                                 # [ : 12 -> 6 m

        # ---- L: Road look, asphalt, on the placed dirt road; undo + redo
        g.tap(0x56)                                      # V: Road look
        TB.check("V: the mode button is lit (a road mode)", lit(g, KEY_V))
        TB.check("L  Road look shows the Asphalt X button", has(g, 1000 + 0x58))
        g.tap(0x58)                                      # X: asphalt
        time.sleep(0.3)
        TB.check("L  X lit Asphalt", lit(g, 1000 + 0x58))
        b0, b1 = brush_at(g, PA)
        TB.check(f"L  the look stroke rebuilt the road part ({b0:#x} -> {b1:#x})", b1 != b0 and b1 != 0)
        undo(g)
        b2 = vb(g, PA)
        TB.check(f"L  Ctrl+Z rebuilt it again ({b2:#x})", b2 not in (0, b1))
        redo(g)
        b3 = vb(g, PA)
        TB.check(f"L  Ctrl+Y rebuilt it again ({b3:#x})", b3 not in (0, b2))

        # ---- O: Road opacity, worn
        g.tap(0x56)                                      # V: Road opacity
        g.tap(0x5A)                                      # Z: worn 30 %
        b0, b1 = brush_at(g, PO)
        TB.check(f"O  the opacity stroke rebuilt the road part ({b0:#x} -> {b1:#x})", b1 != b0 and b1 != 0)

        # ---- U: Road tint, Red clay 100 %, then undone
        g.tap(0x56)                                      # V: Road tint
        g.tap(0x58)                                      # X: Grey
        g.tap(0x58)                                      # X: Red clay
        for _ in range(8):
            g.tap(0x4C)                                  # L: +5 % (60 -> 100)
        b0, b1 = brush_at(g, PU)
        TB.check(f"U  the tint stroke rebuilt the road part ({b0:#x} -> {b1:#x})", b1 != b0 and b1 != 0)
        look_over(g, mid, 32.0, "b1_placed_tinted_before_undo.png")
        undo(g)
        TB.check("U  Ctrl+Z rebuilt it (the tint is checked gone in the saved file)", vb(g, PU) not in (0, b1))
        look_over(g, mid, 32.0, "b2_placed_after.png")

        # ---- S: the shipped asphalt: look (dirt, the mask) then tint, brush 20 m
        for _ in range(7):
            g.tap(VK_RB)                                 # ] : 6 -> 20 m
        g.tap(0x56)                                      # V: Ground
        g.tap(0x56)                                      # V: Road look
        g.tap(0x5A)                                      # Z: dirt
        TB.check("S  Z lit Dirt", lit(g, 1000 + 0x5A))
        B2.aim_at(g, SHIP[0], SHIP[1], alt=28.0)
        stroke(g)
        look_over(g, SHIP, 32.0, "b3_shipped_dirt_look.png")
        g.tap(0x56)                                      # V: Road opacity
        g.tap(0x56)                                      # V: Road tint (still Red clay 100 %)
        b0, b1 = brush_at(g, SHIP, alt=28.0)
        TB.check(f"S  the tint stroke rebuilt the shipped road part ({b0:#x} -> {b1:#x})", b1 != b0 and b1 != 0)
        look_over(g, SHIP, 32.0, "b4_shipped_tinted.png")
        g.tap(0x56)                                      # V: back to Ground

        # ---- W: tool 1, a dirt road, then a white solid stripe down its middle
        g.press(101)
        time.sleep(0.6)
        g.tap(0x52)                                      # R: Asphalt
        g.tap(0x52)                                      # R: Dirt
        TB.check("W  Dirt is not a stripe type (no U button)", not has(g, KEY_U))
        r0 = nverts(g, RA)
        p0 = nverts(g, RA, PAINT)
        two_clicks(g, RA, RB)
        r1, p1 = nverts(g, RA), nverts(g, RA, PAINT)
        TB.say(f"   W  dirt road: road vertices {r0} -> {r1}, lane paint {p0} -> {p1}")
        TB.check("W  the dirt road was laid", r1 > r0)
        g.tap(0x52)                                      # R: White stripe
        TB.check("W  White stripe has the Solid / Dashed U button, Solid (not lit)", has(g, KEY_U) and not lit(g, KEY_U))
        TB.check("W  ... and the stripe width slider", has(g, 600 + 12))
        two_clicks(g, (RA[0] + 3.0, RA[1] + 1.26), (RB[0] - 3.0, RB[1] - 1.26))
        p2 = nverts(g, RA, PAINT)
        TB.say(f"   W  white stripe: lane paint {p1} -> {p2}")
        TB.check("W  the white stripe added lane paint", p2 > p1)
        undo(g)
        TB.check(f"W  Ctrl+Z took it away ({nverts(g, RA, PAINT)})", nverts(g, RA, PAINT) == p1)
        redo(g)
        TB.check(f"W  Ctrl+Y put it back ({nverts(g, RA, PAINT)})", nverts(g, RA, PAINT) == p2)

        # ---- Y: yellow dashed, 2 m to one side
        g.tap(0x55)                                      # U: dashed
        TB.check("Y  U lit Dashed", lit(g, KEY_U))
        g.tap(0x52)                                      # R: Yellow stripe
        TB.check("Y  Yellow stripe keeps the stripe buttons", has(g, KEY_U))
        n = (0.386 * 2.0, -0.922 * 2.0)
        two_clicks(g, (RA[0] + 3.0 + n[0], RA[1] + 1.26 + n[1]), (RB[0] - 3.0 + n[0], RB[1] - 1.26 + n[1]))
        p3 = nverts(g, RA, PAINT)
        TB.say(f"   Y  yellow dashed: lane paint {p2} -> {p3} (solid white added {p2 - p1})")
        TB.check("Y  the dashed yellow added lane paint, in pieces (more vertices per metre than... at least some)", p3 > p2)
        B2.aim_at(g, (RA[0] + RB[0]) / 2, (RA[1] + RB[1]) / 2, alt=18.0)
        time.sleep(1.0)
        g.shot("b5_stripes_close.png")
        look_over(g, ((RA[0] + RB[0]) / 2, (RA[1] + RB[1]) / 2), 40.0, "b6_stripes.png")

        # ---- R: save
        g.tap(0x53, 0x11)
        time.sleep(10.0)
        g.shot("b7_saved.png")
    finally:
        g.end()
    g = start()
    try:
        p4 = nverts(g, RA, PAINT)
        TB.check(f"R  after a restart the lane paint is as saved ({p4}, saved {p3})", p4 == p3)
        look_over(g, ((RA[0] + RB[0]) / 2, (RA[1] + RB[1]) / 2), 18.0, "b8_stripes_after_restart.png")
        look_over(g, SHIP, 32.0, "b9_shipped_after_restart.png")
        look_over(g, mid, 32.0, "b10_placed_after_restart.png")
    finally:
        g.end()
    TB.say(f"\n{sum(T.OK)}/{len(T.OK)} checks passed")
    open(os.path.join(HERE, "tbrush.txt"), "w", encoding="utf-8").write("\n".join(LOG) + "\n")


if __name__ == "__main__":
    main()
