r"""timport.py - LIVE test of tool 4's I (import 3D models) on the SCRATCH COPY EditorTest (tbed.py setup first).
Writes the test models (make_test_models.py) into EditorTest\Import, then: I; I again (nothing new); the game's file table counts;
N places the pyramid at A and (] next) the sign box at B; type + collision body from the object manager; pictures of the sign's
front from straight ahead; Ctrl+S; a restart: both back, picture again. Pictures i1..i5."""
import os
import struct
import subprocess
import sys
import time

sys.argv = sys.argv[:1]
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-flatten\livetest")
import tbed as TB  # noqa: E402

B, B2, T = TB.B, TB.B2, TB.T
T.OUT = HERE
MGR = 0x026B1AA0
FILES = 0x012CC128
A = (280.0, -150.0)
BOX = (310.0, -150.0)


def imported_objects(g):
    out = []
    n = g.u(MGR + 0x5000)
    for i in range(min(n, 0x1400)):
        o = g.u(MGR + 4 * i)
        if not o:
            continue
        name = g.rd(o + 0x8C8, 200).split(b"\0")[0].decode("latin1", "replace")
        if "Imported~" in name:
            out.append((name.rsplit("/", 1)[-1], g.u(o + 0x9D0), g.u(o + 0xC0C), struct.unpack("<3f", g.rd(o + 0x30, 12))))
    return out


def file_counts(g):
    out = []
    for table in range(3):
        n, base = g.u(FILES + table * 4), g.u(FILES + 0x10 + table * 4)
        c = 0
        for i in range(n):
            if b"Imported~" in g.rd(base + i * 0x110, 0x100).split(b"\0")[0]:
                c += 1
        out.append(c)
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


def place_at(g, spot):
    B2.aim_at(g, spot[0], spot[1], alt=25.0)
    cx, cy, w, h = g.client()
    g.move(w // 2, h // 2)
    g.tap(0x4E)                                          # N: carry the chosen model
    time.sleep(0.8)
    g.move(w // 2 + 2, h // 2)
    time.sleep(0.5)
    g.click(w // 2, h // 2)                              # place it
    time.sleep(1.5)


def look_at_front(g, name):
    H = B.heights(g)
    y = B.ground(H, BOX[0], BOX[1])
    eye = (BOX[0], y + 1.6, BOX[1] + 11.0)
    yaw, d = B.yaw_toward(g, eye[0], eye[1], eye[2], 0.0, -1.0)
    B.put_cam(g, eye[0], eye[1], eye[2], yaw, 0.0)
    time.sleep(1.5)
    g.shot(name)


def main():
    subprocess.run([sys.executable, os.path.join(HERE, "make_test_models.py"), os.path.join(TB.DST, "Import")], check=True)
    B.MODE = "new"
    B.setup()
    g = start()
    try:
        g.press(104)                                     # tool 4
        time.sleep(0.5)
        before = file_counts(g)
        g.tap(0x49)                                      # I (the key: the panel's buttons move as its text changes)
        time.sleep(2.0)
        g.shot("i1_imported.png")
        after = file_counts(g)
        TB.say(f"   files named Imported~ in the game's tables (objects, world, textures): before {before}, after I {after}")
        TB.check("I made 2 descriptions, 2 meshes, 1 picture", after == [2, 2, 1])
        g.tap(0x49)
        time.sleep(1.5)
        TB.check("I again: nothing new (the same files import once)", file_counts(g) == after)
        place_at(g, BOX)                                 # the chosen one: after an I with nothing new, the last imported (sign box)
        g.tap(0xDB)                                      # [ the model before it: the pyramid
        time.sleep(0.5)
        place_at(g, A)
        objs = imported_objects(g)
        TB.say(f"   placed: {[(n, hex(t), hex(b), tuple(round(v, 1) for v in p)) for n, t, b, p in objs]}")
        TB.check("both models are in the world as buildings (0x100)", len(objs) == 2 and all(t == 0x100 for _, t, _, _ in objs))
        time.sleep(1.0)
        look_at_front(g, "i2_sign_front.png")
        objs = imported_objects(g)
        TB.check("the sign box has a collision body with the camera beside it", any("signbox" in n and b != 0 for n, _, b, _ in objs))
        B2.aim_at(g, A[0], A[1], alt=12.0)
        g.shot("i3_pyramid.png")
        g.tap(0x53, 0x11)                                # Ctrl+S
        time.sleep(10.0)
        g.shot("i4_saved.png")
    finally:
        g.end()
    g = start()
    try:
        g.press(104)
        time.sleep(1.0)
        objs = imported_objects(g)
        TB.say(f"   after a restart: {[(n, hex(t)) for n, t, _, _ in objs]}")
        TB.check("after save + restart both imported objects load (0x100)", len(objs) == 2 and all(t == 0x100 for _, t, _, _ in objs))
        TB.check("their files are in the saved indexes (the game's tables hold them)", file_counts(g) == [2, 2, 1])
        look_at_front(g, "i5_sign_after_restart.png")
    finally:
        g.end()
    print(f"{sum(T.OK)}/{len(T.OK)}")


if __name__ == "__main__":
    main()
