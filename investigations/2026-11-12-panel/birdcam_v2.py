"""birdcam v2 (player 2026-11-12): the bird's-eye view no longer spins, it turns with the car and keeps the full HUD.
It is now chase view 3 with a flag (the HUD draws only in views 1..3); the chase camera's eye / aim outputs are
replaced at its exit. Height + tilt are panel values."""
import io
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")

s = t.index("# ---- birdcam: the circling bird's-eye camera on the C key")
e = t.index('PATCHES["birdcam"] = _birdcam()\n') + len('PATCHES["birdcam"] = _birdcam()\n')
new = r'''# ---- birdcam: a bird's-eye view on the C key (player 2026-11-06: "if we press C cycling to mode 4, it triggers that
# camera ... I sometimes drive with that camera for no reason"; "if we are on that camera ... the camera can't be
# switched. We need to Reset the car"). C order 1 -> 2 -> 3 -> bird -> 1.
# v2 (player 2026-11-12: "it spins around like the shipped game, and the HUD is hidden ... make it so it shows correct
# way so I can drive nicely"; "the birds view has the full HUD"; modal: driving view 15 m up, 47 deg, height + tilt
# sliders). The v1 view was the cutscene orbit, mode 4 of [cam+0x9ed0]; every HUD part tests views 1..3 (0x0045ea90,
# 0x0045f432, 0x0045f553, 0x0046481e, 0x00467ee1, 0x004433c5), so mode 4 hid it. v2 STAYS IN VIEW 3 with BC_ON set:
#   0x004018c0 (the chase camera: ecx = camera, args eye / aim / up, offsets from the car's point car[+0x1e84]) records
#   its camera at the entry (BC_ENTRY) and, at its exit 0x00401b3c (BC_EXIT), while the camera is in view 3 with BC_ON,
#   replaces eye and aim: eye = -forward x BACK + world up x HIGH, aim = forward x LEAD (forward = the car's
#   car[+0x20] / [+0x28] made level and unit). No spin, nose = screen up, no speed stretch; the game's up vector stays.
# C in view 3 sets BC_ON (still view 3); C in the bird view clears it and goes on as stock (3 -> 0 -> 1); C in any
# other view clears it, so the plain view 3 is never skipped. Debug out (fly camera, view 0) keeps the stock order.
# The game's own under-water view is still the stock orbit, stamped (BC_STAMP = its start time [cam+0x9fe4], which every
# 0x00401710 call rewrites) so C can leave it but never a cutscene (0x00423531 also follows + 0.5 rad/s).
BC_CAVE = HL_VA + 0x1C900                        # .. +0x1C9C0 the C key
BC_ENTRY = HL_VA + 0x1C9C0                       # .. +0x1CA00 the chase camera's entry: which camera
BC_WATER = HL_VA + 0x1CA00                       # .. +0x1CA40 the stock water call, stamped
BC_STAMP = HL_VA + 0x1CA40                       # dword: [cam+0x9fe4] of the newest water view
BC_ON = HL_VA + 0x1CA44                          # dword: 1 = the bird view is on (in view 3)
BC_CAM = HL_VA + 0x1CA48                         # dword: the camera of the chase-camera call running now
BC_BACK = HL_VA + 0x1CA4C                        # float: -(metres behind the car)
BC_HIGH = HL_VA + 0x1CA50                        # float: metres above the car's point
BC_LEAD = HL_VA + 0x1CA54                        # float: the aim, metres ahead of the car
BC_EPS = HL_VA + 0x1CA58                         # float: forward's level length squared below this = the game's view
BC_EXIT = HL_VA + 0x1CA60                        # .. +0x1CB00 the chase camera's exit
BIRD_H_RANGE, BIRD_H_DEFAULT = (5.0, 50.0), 15.0          # metres above the car
BIRD_TILT_RANGE, BIRD_TILT_DEFAULT = (20.0, 85.0), 47.0   # degrees down to the aim point
BIRD_BACK_SHARE = 8.0 / 14.0                     # the eye's share of the level eye-to-aim distance (8 m back, 6 ahead)
BIRD_H, BIRD_TILT = BIRD_H_DEFAULT, BIRD_TILT_DEFAULT


def bird_geometry(h=None, tilt=None):
    """(back, high, lead) metres for a height and a tilt: the car keeps its place on screen at any setting"""
    h = BIRD_H if h is None else h
    tilt = BIRD_TILT if tilt is None else tilt
    level = h / math.tan(math.radians(tilt))
    return level * BIRD_BACK_SHARE, h, level * (1.0 - BIRD_BACK_SHARE)


def _birdcam():
    cave = _s2asm(f"""
        mov eax, dword ptr [esi+0x9ed0]
        cmp eax, 4
        je four
        ja skip
        cmp eax, 3
        jne clear
        cmp dword ptr [0x012d0c90], 0
        jne clear
        cmp dword ptr [0x012d0c88], 0
        je clear
        cmp dword ptr [{BC_ON:#x}], 0
        jne clear
        mov dword ptr [{BC_ON:#x}], 1
        jmp done
    clear:
        mov dword ptr [{BC_ON:#x}], 0
        jmp stock
    four:
        mov eax, dword ptr [{BC_STAMP:#x}]
        test eax, eax
        jz skip
        cmp eax, dword ptr [esi+0x9fe4]
        jne skip
        mov eax, dword ptr [0x012d0c88]
        test eax, eax
        jz skip
        push eax
        push 1
        mov ecx, esi
        call 0x00402530
    done:
        mov dword ptr [0x012d0c6c], ebx
    skip:
        jmp 0x00402efe
    stock:
        jmp 0x00402ef1
    """, BC_CAVE, BC_ENTRY)
    entry = _s2asm(f"""
        mov dword ptr [{BC_CAM:#x}], ecx
        mov eax, dword ptr [ecx+0x9ef0]
        jmp 0x004018c6
    """, BC_ENTRY, BC_WATER)
    water = _s2asm(f"""
        pop eax
        call 0x00401710
        mov ecx, dword ptr [0x02610010]
        mov eax, dword ptr [ecx+0x9fe4]
        mov dword ptr [{BC_STAMP:#x}], eax
        jmp 0x00439a27
    """, BC_WATER, BC_STAMP)
    exit_ = _s2asm(f"""
        add esp, 0x1c
        mov ecx, dword ptr [{BC_CAM:#x}]
        test ecx, ecx
        jz out
        cmp dword ptr [ecx+0x9ed0], 3
        jne out
        cmp dword ptr [{BC_ON:#x}], 0
        je out
        mov eax, dword ptr [ecx+0x9ef0]
        test eax, eax
        jz out
        movss xmm0, dword ptr [eax+0x20]
        movss xmm1, dword ptr [eax+0x28]
        movaps xmm2, xmm0
        mulss xmm2, xmm0
        movaps xmm3, xmm1
        mulss xmm3, xmm1
        addss xmm2, xmm3
        comiss xmm2, dword ptr [{BC_EPS:#x}]
        jb out
        sqrtss xmm2, xmm2
        divss xmm0, xmm2
        divss xmm1, xmm2
        mov edx, dword ptr [esp+4]
        movaps xmm2, xmm0
        mulss xmm2, dword ptr [{BC_BACK:#x}]
        movss dword ptr [edx], xmm2
        mov ecx, dword ptr [{BC_HIGH:#x}]
        mov dword ptr [edx+4], ecx
        movaps xmm2, xmm1
        mulss xmm2, dword ptr [{BC_BACK:#x}]
        movss dword ptr [edx+8], xmm2
        mov edx, dword ptr [esp+8]
        movaps xmm2, xmm0
        mulss xmm2, dword ptr [{BC_LEAD:#x}]
        movss dword ptr [edx], xmm2
        mov dword ptr [edx+4], 0
        mulss xmm1, dword ptr [{BC_LEAD:#x}]
        movss dword ptr [edx+8], xmm1
    out:
        ret 0xc
    """, BC_EXIT, BC_EXIT + 0xA0)
    back, high, lead = bird_geometry()
    data = struct.pack("<IIIffff", 0, 0, 0, -back, high, lead, 0.01)
    return [
        (0x00402EE8, bytes.fromhex("83bed09e000003770d"), _s2jmp(0x00402EE8, BC_CAVE, 9),
         "C key: 1 -> 2 -> 3 -> bird's-eye -> 1"),
        (BC_CAVE, bytes(len(cave)), cave, f"bird's-eye C-key cave ({len(cave)} bytes)"),
        (0x004018C0, bytes.fromhex("8b81f09e0000"), _s2jmp(0x004018C0, BC_ENTRY, 6),
         "chase camera entry: remember which camera"),
        (BC_ENTRY, bytes(len(entry)), entry, f"bird's-eye entry cave ({len(entry)} bytes)"),
        (0x00401B3C, bytes.fromhex("83c41cc20c00"), _s2jmp(0x00401B3C, BC_EXIT, 6),
         "chase camera exit: the bird's-eye eye and aim"),
        (BC_EXIT, bytes(len(exit_)), exit_, f"bird's-eye exit cave ({len(exit_)} bytes)"),
        (0x00439A22, bytes.fromhex("e8e97cfcff"), b"\xe8" + struct.pack("<i", BC_WATER - 0x00439A27),
         "the car-under-water view is stamped, so C can leave it"),
        (BC_WATER, bytes(len(water)), water, f"bird's-eye water stamp ({len(water)} bytes)"),
        (BC_STAMP, bytes(len(data)), data,
         f"bird's-eye data: {back:.2f} m back, {high:.1f} m up, aim {lead:.2f} m ahead ({BIRD_TILT:g} deg)"),
    ]


def set_birdcam(height=None, tilt=None):
    """(Re)build PATCHES['birdcam'] with the bird's-eye height (m) and tilt (degrees down)"""
    global BIRD_H, BIRD_TILT
    height = BIRD_H if height is None else float(height)
    tilt = BIRD_TILT if tilt is None else float(tilt)
    for what, v, (lo, hi) in (("bird's-eye height", height, BIRD_H_RANGE), ("bird's-eye tilt", tilt, BIRD_TILT_RANGE)):
        if not lo <= v <= hi:
            raise ValueError(f"{what} {v:g} is outside {lo:g}..{hi:g}")
    BIRD_H, BIRD_TILT = height, tilt
    PATCHES["birdcam"] = _birdcam()


set_birdcam(_saved("bird_height_m", BIRD_H_DEFAULT), _saved("bird_tilt_deg", BIRD_TILT_DEFAULT))
'''
t = t[:s] + new + t[e:]

a = '''    "blinkers": ("blink_idle", lambda v: set_blinkers(idle=v), lambda: BLINK_IDLE, "x", BLINK_IDLE_RANGE,
                 BLINK_IDLE_DEFAULT),
'''
assert t.count(a) == 1
t = t.replace(a, a + '''    "birdcam": ("bird_height_m", lambda v: set_birdcam(height=v), lambda: BIRD_H, "m", BIRD_H_RANGE, BIRD_H_DEFAULT),
    "birdtilt": ("bird_tilt_deg", lambda v: set_birdcam(tilt=v), lambda: BIRD_TILT, "deg", BIRD_TILT_RANGE,
                 BIRD_TILT_DEFAULT),
''')
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("birdcam v2 done")
