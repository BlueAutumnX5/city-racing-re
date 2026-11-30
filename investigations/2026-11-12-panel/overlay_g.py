"""Queued 1 (player 2026-11-13): "make the G button to hide the top left stats" - G shows / hides the developer overlay.
racemod: the overlay gate reads our own flag (shown at start), the stock G handler (wireframe, Debug-out only) flips it."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")

old = '''PATCHES["overlay"] = [
    (0x00402655, bytes.fromhex("0f8402080000"), b"\\x90" * 6,
     "developer overlay always on (no Debug-out side effects)"),
]
'''
assert old in s
s = s.replace(old, '''PATCHES["overlay"] = []                         # built at OV_CAVE below (the G key needs the .crhl section)
''')

anchor = "\n\nset_birdcam(_saved(\"bird_height_m\", BIRD_H_DEFAULT), _saved(\"bird_tilt_deg\", BIRD_TILT_DEFAULT))\n"
assert anchor in s
add = '''

# ---- overlay + G (player 2026-11-13: "make the G button to hide the top left stats"): the overlay's gate 0x0040264a
# `cmp [Debug out], 0; ... je skip` now compares OV_FLAG (1 = shown at start) instead of the Debug-out flag, so the
# overlay draws without Debug out's side effects (Esc quits, no camera terrain check) - same as the old 6-byte NOP.
# G: the window procedure's key switch sends 'G' to 0x0045693d, the wireframe toggle that only runs with Debug out
# (je 0x004567df otherwise). There a jmp to OV_CAVE: Debug out on -> the stock wireframe path as before; else, not
# in the text-entry state ([0x012d0c84] == 1, esi = 1 there) and not a key auto-repeat (lparam bit 30, [esp+0x24]
# in the switch: wndproc args + sub 8 + 3 pushes), flip OV_FLAG. edi = 0 there (0x0045675e).
OV_CAVE = HL_VA + 0x1D800                        # .. +0x1D840 (free gap after the bird-view arrow's BA_T)
OV_FLAG = HL_VA + 0x1D840                        # dword: 1 = the overlay shows (G flips it)


def _overlay():
    cave = _s2asm(f"""
        cmp dword ptr [0x012d0c90], edi
        jne 0x00456949
        cmp dword ptr [0x012d0c84], esi
        je 0x004567df
        test dword ptr [esp+0x24], 0x40000000
        jnz 0x004567df
        xor dword ptr [{OV_FLAG:#x}], 1
        jmp 0x004567df
    """, OV_CAVE, OV_FLAG)
    return [
        (0x0040264a, bytes.fromhex("833d900c2d0100"), b"\\x83\\x3d" + struct.pack("<I", OV_FLAG) + b"\\x00",
         "developer overlay: shown while OV_FLAG is 1 (no Debug-out side effects)"),
        (0x0045693d, bytes.fromhex("393d900c2d01"), _s2jmp(0x0045693d, OV_CAVE, 6),
         "developer overlay: G shows / hides it (Debug out keeps the stock wireframe key)"),
        (OV_CAVE, bytes(len(cave)), cave, "developer overlay: the G key cave"),
        (OV_FLAG, bytes(4), struct.pack("<I", 1), "developer overlay: shown at start"),
    ]


PATCHES["overlay"] = _overlay()
'''
s = s.replace(anchor, add + anchor, 1)

dep = '"birdcam": ["hlsect"], "mapicons": ["hlsect"],'
assert s.count(dep) == 1
s = s.replace(dep, '"birdcam": ["hlsect"], "mapicons": ["hlsect"], "overlay": ["hlsect"],')
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))

q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
o = '''"of cars and more.\\n\\nGreat for testing. Turn it off for clean videos and screenshots."),'''
assert o in t, "panel text"
t = t.replace(o, '''"of cars and more.\\n\\nIn the game, press G to hide or show it (it starts shown).\\n\\n"
                "Great for testing. Turn it off for clean videos and screenshots."),''')
t = t.replace('"overlay": ("Developer overlay", "FPS, loaded chunks and car count on screen.",',
              '"overlay": ("Developer overlay", "FPS, loaded chunks and car count on screen (G hides it).",')
open(q, "wb").write(t.encode("utf-8"))
print("overlay G done")
