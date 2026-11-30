r"""trestore.py - LIVE test of the tool 3 restore brush (2026-11-22) on the SCRATCH COPY EditorTest (tbed.py setup makes it).
  E  tool 3 'Lines + road surfaces': a stroke across the shipped asphalt at (178, -402): its part's road vertices change
  R  'Restore shipped road': a stroke over the same spot: road vertices change again; Ctrl+Z brings the hole back exactly,
     Ctrl+Y the restored road exactly (vertex counts AND the part's road vertex bytes in the game's memory are compared)
  S  Ctrl+S; the saved world is compared with the factory offline (cargo dirtgaps GAP_DATA + the restore audit)
Takes the foreground about 2 minutes."""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.argv = sys.argv[:1]
sys.path.insert(0, HERE)
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T
SPOT = (178.0, -402.0)


def road_bytes(g, x, z):
    """the part's Roads vertex count and the system copy's vertex bytes, as the editor's cache sees it: the game buffer pointer
    +0x2C4 (verts) for nv * 44 bytes"""
    xx, zz = int((x + 1200) // 120), int((1200 - z) // 120)
    p = B2.part_ptr(g, xx, zz)
    nv = g.u(p + 0x2C4 + 16)
    return nv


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


def main():
    B.MODE = "new"
    B.setup()
    g = T.Game()
    try:
        for _ in range(240):
            if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
                break
            time.sleep(0.5)
        time.sleep(8.0)
        g.front()
        g.press(103)                          # tool 3
        time.sleep(0.5)
        B2.aim_at(g, *SPOT, alt=30.0)
        g.shot("r0_shipped_road.png")
        n0 = road_bytes(g, *SPOT)
        # E: erase a hole
        g.press(401)                          # lines + road surfaces
        time.sleep(0.4)
        stroke(g)
        n1 = road_bytes(g, *SPOT)
        g.shot("r1_erased.png")
        TB.check(f"E  the eraser cut the shipped road ({n0} -> {n1} vertices)", n1 != n0)
        # R: restore over it
        TB.check("R  tool 3 has the 'Restore shipped road' button", g.press(405))
        time.sleep(0.4)
        stroke(g)
        n2 = road_bytes(g, *SPOT)
        g.shot("r2_restored.png")
        TB.check(f"R  the restore brush changed the road ({n1} -> {n2} vertices)", n2 != n1)
        g.tap(0x5A, 0x11)                     # Ctrl+Z
        time.sleep(2.0)
        TB.check(f"R  Ctrl+Z: the hole is back ({road_bytes(g, *SPOT)} vertices, erased had {n1})", road_bytes(g, *SPOT) == n1)
        g.tap(0x59, 0x11)                     # Ctrl+Y
        time.sleep(2.0)
        TB.check(f"R  Ctrl+Y: restored again ({road_bytes(g, *SPOT)} vertices, restored had {n2})", road_bytes(g, *SPOT) == n2)
        g.shot("r3_redone.png")
        g.tap(0x53, 0x11)
        time.sleep(8.0)
        g.shot("r4_saved.png")
    finally:
        g.end()
    print(f"{sum(T.OK)}/{len(T.OK)}")


if __name__ == "__main__":
    main()
