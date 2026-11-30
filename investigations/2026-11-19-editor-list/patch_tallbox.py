r"""patch_tallbox.py (2026-11-19): `tallland` also raises the land's on-screen test box (player: "if we above 80 meters, if we
look up, the terrain that still visible is disappearing ... at like 80 to 90 meters, we need to really look up").
Edits racemod.py ATOMICALLY (temp file, py_compile, os.replace). Run once; it refuses to run twice."""
import os
import py_compile
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(PATH, encoding="utf-8").read()
if "TL_BOX_SITES" in s:
    sys.exit("already patched")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:80])
    s = s.replace(a, b)


rep('''TL_CAVE = HL_VA + 0x1E800                        # .. +0x1E8F0 the miss path; +0xF0 K, 0.001
TALL_K = 6.0''', '''TL_CAVE = HL_VA + 0x1E800                        # .. +0x1E8F0 the miss path; +0xF0 K, 0.001; +0xF8 box bottom, height
TALL_K = 6.0
# 2026-11-19 (player: "if we above 80 meters, if we look up, the terrain that still visible is disappearing ... worse the
# further we go ... at like 80 to 90 meters, we need to really look up for it to disappear. The collision is fine"): every
# 120 m land part is drawn only if its 8 box CORNERS (part+0x5350, 12 bytes each) pass the view test (0x0042b5c0 / 0x0042b62c
# -> 0x004014d0 -> part+0x110; the grass groups keep a pointer to the same corners, 0x0042ed7e -> 0x00450e70). 0x00428f30
# builds them from min.y = 0 (0x00428f75) and size.y = MaxAlt 80 (0x00428fd5 -> max, size +0x53b4): land over 80 m is cut
# off as soon as the box leaves the view, i.e. when looking up. Only the CORNERS change: their bottom y comes from
# TL_BOX_BOTTOM (the two `mov edx, [esi+0x533c]` at 0x004290DA / 0x004291D5) and their height from TL_BOX_HEIGHT (the
# `movss xmm0, [esi+0x53b4]` at 0x00429181), same lengths, no cave code. min / max / size / centre / radius stay as they
# were: the part streaming (0x00431c58), the land LOD and the distance tests (0x0042b0e9 / 0x0042b359, centre + radius) do
# not change. -40 .. 260: under the editor's lowest land (-20) and over the collision ceiling (241).
TL_BOX_BOTTOM, TL_BOX_HEIGHT = -40.0, 300.0
TL_BOX_SITES = ((0x004290DA, "8b963c530000", "8b15", "bottom corners 0-3 (first read)"),
                (0x004291D5, "8b963c530000", "8b15", "bottom corner 6 (second read)"),
                (0x00429181, "f30f1086b4530000", "f30f1005", "top corners 4-7: bottom + this height"))''')

rep('''        (data, bytes(8), struct.pack("<2f", TALL_K, 0.001), f"tall land: K = {TALL_K:g}"),
    ]''', '''        (data, bytes(8), struct.pack("<2f", TALL_K, 0.001), f"tall land: K = {TALL_K:g}"),
        (data + 8, bytes(8), struct.pack("<2f", TL_BOX_BOTTOM, TL_BOX_HEIGHT),
         f"tall land: the land parts' view-test corners from {TL_BOX_BOTTOM:g} m, {TL_BOX_HEIGHT:g} m tall (was 0, 80)"),
    ] + [(a, bytes.fromhex(old), bytes.fromhex(op) + struct.pack("<I", data + 8 + (4 if op == "f30f1005" else 0)),
          f"tall land: land part view test, {what}") for a, old, op, what in TL_BOX_SITES]''')

tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, PATH)
print("racemod.py patched")
