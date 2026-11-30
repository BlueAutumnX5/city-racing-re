"""Player 2026-11-13 modal "G cycles 3 steps": G = everything -> stats hidden -> clean picture (no HUD) -> everything.
Replaces the overlay_g.py block: overlay = the gate on OV_SHOW (+ OV_ON marker); new extra `hudkey` = the G cave and
the two HUD gates (race arrow 0x0045ea60 entry, driving parts 0x0046b3b1)."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")

a = s.index("\n\n# ---- overlay + G (player 2026-11-13")
b = s.index('PATCHES["overlay"] = _overlay()\n', a) + len('PATCHES["overlay"] = _overlay()\n')
new = '''

# ---- overlay + hudkey (player 2026-11-13: "make the G button to hide the top left stats"; "a hotkey to hide the hud in
# gameplay is good QoL tho for screenshots"; modal "G cycles 3 steps": everything -> stats hidden -> clean picture).
# overlay: its gate 0x0040264a `cmp [Debug out], 0; ... je skip` compares OV_SHOW instead (1 at start), so the overlay
#   draws without Debug out's side effects (Esc quits, no camera terrain check) - like the old 6-byte NOP - and OV_ON = 1
#   tells hudkey the overlay is there.
# hudkey: the window procedure's key switch sends 'G' to 0x0045693d, the wireframe toggle that only runs with Debug out
#   (je 0x004567df otherwise). A jmp to HK_CAVE: Debug out on -> the stock wireframe path; else, not in the menu's text
#   field ([0x012d0c84] == 1 while a name is typed, esi = 1 there) and not a key auto-repeat (lparam bit 30 =
#   [esp+0x24] in the switch: wndproc args + sub 8 + 3 pushes): HK_STEP 0 -> 1 -> 2 -> 0 (0 -> 2 without the overlay);
#   OV_SHOW = step 0, HK_HIDE = step 2. edi = 0 there (0x0045675e).
#   HK_HIDE skips the driving HUD 0x0046b330's parts (speedometer + gear + shift bar via hudfix's door, minimap,
#   messages, offers...: the block 0x0046b3ba..0x0046b3f9 that a menu skips too) and the race arrow 0x0045ea60 at its
#   entry (Panini draws it from its own pass, not from 0x0046b333). The pause menu (0x0046a7e0) always draws.
HK_CAVE = HL_VA + 0x1D800                        # .. +0x1D880 the G key (free gap after the bird-view arrow's BA_T)
HK_ARROW = HL_VA + 0x1D880                       # .. +0x1D8A0 the race arrow's entry
HK_GATE = HL_VA + 0x1D8A0                        # .. +0x1D8E0 the HUD parts' gate
OV_SHOW = HL_VA + 0x1D8E0                        # dword: 1 = the overlay draws (overlay sets 1, G changes it)
OV_ON = HL_VA + 0x1D8E4                          # dword: 1 = the overlay extra is in (written by overlay)
HK_STEP = HL_VA + 0x1D8E8                        # dword: 0 everything, 1 no stats, 2 clean picture
HK_HIDE = HL_VA + 0x1D8EC                        # dword: 1 = no driving HUD, no race arrow


def _overlay():
    return [
        (0x0040264a, bytes.fromhex("833d900c2d0100"), b"\\x83\\x3d" + struct.pack("<I", OV_SHOW) + b"\\x00",
         "developer overlay: draws while OV_SHOW is 1 (no Debug-out side effects; hudkey's G hides it)"),
        (OV_SHOW, bytes(8), struct.pack("<II", 1, 1), "developer overlay: shown at start; the overlay is in"),
    ]


def _hudkey():
    key = _s2asm(f"""
        cmp dword ptr [0x012d0c90], edi
        jne 0x00456949
        cmp dword ptr [0x012d0c84], esi
        je 0x004567df
        test dword ptr [esp+0x24], 0x40000000
        jnz 0x004567df
        mov eax, dword ptr [{HK_STEP:#x}]
        inc eax
        cmp eax, 1
        jne two
        cmp dword ptr [{OV_ON:#x}], edi
        jne store
        inc eax
    two:
        cmp eax, 2
        jbe store
        xor eax, eax
    store:
        mov dword ptr [{HK_STEP:#x}], eax
        xor edx, edx
        test eax, eax
        sete dl
        mov dword ptr [{OV_SHOW:#x}], edx
        xor edx, edx
        cmp eax, 2
        sete dl
        mov dword ptr [{HK_HIDE:#x}], edx
        jmp 0x004567df
    """, HK_CAVE, HK_ARROW)
    arrow = _s2asm(f"""
        cmp dword ptr [{HK_HIDE:#x}], 0
        je draw
        ret
    draw:
        mov edx, dword ptr [0x012d0c88]
        jmp 0x0045ea66
    """, HK_ARROW, HK_GATE)
    gate = _s2asm(f"""
        cmp dword ptr [{HK_HIDE:#x}], 0
        jne 0x0046b3f9
        cmp dword ptr [esi+0xd8d8], 0
        jne 0x0046b3f9
        jmp 0x0046b3ba
    """, HK_GATE, OV_SHOW)
    return [
        (0x0045693d, bytes.fromhex("393d900c2d01"), _s2jmp(0x0045693d, HK_CAVE, 6),
         "HUD key: G = everything -> no stats -> clean picture (Debug out keeps the stock wireframe key)"),
        (0x0045ea60, bytes.fromhex("8b15880c2d01"), _s2jmp(0x0045ea60, HK_ARROW, 6),
         "HUD key: the race arrow hides with the HUD"),
        (0x0046b3b1, bytes.fromhex("83bed8d80000007" "53f"), _s2jmp(0x0046b3b1, HK_GATE, 9),
         "HUD key: the driving HUD's parts hide (the pause menu still draws)"),
        (HK_CAVE, bytes(len(key)), key, "HUD key: the G key cave"),
        (HK_ARROW, bytes(len(arrow)), arrow, "HUD key: the race arrow's gate"),
        (HK_GATE, bytes(len(gate)), gate, "HUD key: the HUD parts' gate"),
    ]


PATCHES["overlay"] = _overlay()
PATCHES["hudkey"] = _hudkey()
'''
s = s[:a] + new + s[b:]

ex = '"birdcam", "mapicons", "waterlevel",'
assert s.count(ex) == 1
s = s.replace(ex, '"birdcam", "mapicons", "hudkey", "waterlevel",')
dep = '"mapicons": ["hlsect"], "overlay": ["hlsect"],'
assert s.count(dep) == 1
s = s.replace(dep, '"mapicons": ["hlsect"], "overlay": ["hlsect"], "hudkey": ["hlsect"],')
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))
print("hudkey in racemod")
