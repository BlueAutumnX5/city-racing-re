"""Billboards near bridges (player 2026-11-12 modal "Measure to the deck (Recommended)": margin slider 0..60 m, default
60 = stock). New extra `boardbridge` in racemod + a panel row."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:90], s.count(old))
    s = s.replace(old, new)


block = r'''

# ---- boardbridge: race billboards come back near (not on) bridges (player 2026-11-12 modal "Measure to the deck":
# "No race billboards on the plateaus"). A new race offer (0x00440520..: the board's spot 100..175 m away) is refused
# when the static-object query 0x00453fc0(class 0x80 = bridges, point, 60) finds a bridge whose BALL (centre [+0xa18],
# radius [+0x8b4]) + 60 m holds the spot (0x004406b8), and the course's end is trimmed back while its last point is in
# such a ball (0x00440730 / 0x00440764; fewer than 100 points left = no offer). The player's 420 m bridge has a 211 m
# ball: no boards on the cliffs at either end. BB_CAVE answers the same question (thiscall static manager 0x026b1aa0:
# list +0, count +0x5000; args class, point*, margin; ret 0xc; the object or 0) against the bridge's own FOOTPRINT: the
# model box (min *[model+0x25c], size *[model+0x29c], object coordinates) through the object's matrix (rows right +0,
# forward +0x20, position +0x30), the distance outside it in X / Z (height ignored, so under the deck is 0), and the
# player's margin. An object without a model box keeps the stock ball test. Only these three calls; the course props
# (0x00441334, 10 m) and the AI's bridge physics / look-ahead (0x0043dc19, 0x0043dcb1, 0x0043eb1e) are untouched.
BB_MARGIN_RANGE, BB_MARGIN_DEFAULT = (0.0, 60.0), 60.0
BB_MARGIN = BB_MARGIN_DEFAULT
BB_CAVE = HL_VA + 0x1DC00                        # .. +0x1DD00
BB_DATA = HL_VA + 0x1DD00                        # margin, margin^2, 0.5, abs mask
BB_CALLS = (0x004406B8, 0x00440730, 0x00440764)


def _boardbridge():
    cave = _s2asm(f"""
        push ebx
        push esi
        push edi
        push ebp
        mov edi, ecx
        mov ebp, dword ptr [esp+0x18]
        xor esi, esi
    lp:
        cmp esi, dword ptr [edi+0x5000]
        jae none
        mov ebx, dword ptr [edi+esi*4]
        mov eax, dword ptr [esp+0x14]
        test dword ptr [ebx+0x9d0], eax
        je nx
        mov eax, dword ptr [ebx+0x8a4]
        test eax, eax
        je ball
        mov ecx, dword ptr [eax+0x25c]
        test ecx, ecx
        je ball
        mov edx, dword ptr [eax+0x29c]
        test edx, edx
        je ball
        movss xmm0, dword ptr [ebp]
        subss xmm0, dword ptr [ebx+0x30]
        movss xmm1, dword ptr [ebp+4]
        subss xmm1, dword ptr [ebx+0x34]
        movss xmm2, dword ptr [ebp+8]
        subss xmm2, dword ptr [ebx+0x38]
        movaps xmm3, xmm0
        mulss xmm3, dword ptr [ebx]
        movaps xmm4, xmm1
        mulss xmm4, dword ptr [ebx+4]
        addss xmm3, xmm4
        movaps xmm4, xmm2
        mulss xmm4, dword ptr [ebx+8]
        addss xmm3, xmm4
        movaps xmm5, xmm0
        mulss xmm5, dword ptr [ebx+0x20]
        movaps xmm4, xmm1
        mulss xmm4, dword ptr [ebx+0x24]
        addss xmm5, xmm4
        movaps xmm4, xmm2
        mulss xmm4, dword ptr [ebx+0x28]
        addss xmm5, xmm4
        movss xmm6, dword ptr [edx]
        mulss xmm6, dword ptr [{BB_DATA + 8:#x}]
        movss xmm7, dword ptr [ecx]
        addss xmm7, xmm6
        subss xmm3, xmm7
        movss xmm4, dword ptr [{BB_DATA + 12:#x}]
        andps xmm3, xmm4
        subss xmm3, xmm6
        xorps xmm4, xmm4
        maxss xmm3, xmm4
        movss xmm6, dword ptr [edx+8]
        mulss xmm6, dword ptr [{BB_DATA + 8:#x}]
        movss xmm7, dword ptr [ecx+8]
        addss xmm7, xmm6
        subss xmm5, xmm7
        movss xmm4, dword ptr [{BB_DATA + 12:#x}]
        andps xmm5, xmm4
        subss xmm5, xmm6
        xorps xmm4, xmm4
        maxss xmm5, xmm4
        mulss xmm3, xmm3
        mulss xmm5, xmm5
        addss xmm3, xmm5
        comiss xmm3, dword ptr [{BB_DATA + 4:#x}]
        jb hit
        jmp nx
    ball:
        lea edx, [ebx+0xa18]
        mov ecx, ebp
        call 0x00454d50
        fsub dword ptr [ebx+0x8b4]
        fsub dword ptr [{BB_DATA:#x}]
        fldz
        fcomip st(1)
        fstp st(0)
        ja hit
    nx:
        inc esi
        jmp lp
    hit:
        mov eax, ebx
        jmp out
    none:
        xor eax, eax
    out:
        pop ebp
        pop edi
        pop esi
        pop ebx
        ret 0xc
    """, BB_CAVE, BB_DATA)
    data = struct.pack("<fffI", BB_MARGIN, BB_MARGIN * BB_MARGIN, 0.5, 0x7FFFFFFF)
    p = [(BB_CAVE, bytes(len(cave)), cave, f"billboard bridge test: the deck footprint + {BB_MARGIN:g} m"),
         (BB_DATA, bytes(len(data)), data, f"billboard bridge margin {BB_MARGIN:g} m")]
    for site in BB_CALLS:
        p.append((site, b"\xe8" + struct.pack("<i", 0x00453FC0 - (site + 5)), b"\xe8" + struct.pack("<i", BB_CAVE - (site + 5)),
                  f"race offer: the bridge test measures to the deck (+{BB_MARGIN:g} m), not the bridge's ball"))
    return p


def set_boardbridge(m):
    global BB_MARGIN
    lo, hi = BB_MARGIN_RANGE
    if not lo <= float(m) <= hi:
        raise ValueError(f"billboard bridge margin {m} m is outside {lo:g}..{hi:g}")
    BB_MARGIN = float(m)
    PATCHES["boardbridge"] = _boardbridge()


set_boardbridge(_saved("board_bridge_m", BB_MARGIN_DEFAULT))
'''
anchor = "\n\nset_birdcam(_saved(\"bird_height_m\", BIRD_H_DEFAULT), _saved(\"bird_tilt_deg\", BIRD_TILT_DEFAULT))\n"
rep(anchor, block + anchor)
rep('"trafspread", "carlimit", "waterlevel",', '"trafspread", "carlimit", "boardbridge", "waterlevel",')
rep('"carlimit": ["hlsect", "racerfree"],', '"carlimit": ["hlsect", "racerfree"], "boardbridge": ["hlsect"],')
rep('''    "carlimit": ("car_limit", lambda v: set_carlimit(v), lambda: CL_N, "cars", CL_N_RANGE, CL_N_DEFAULT),
''', '''    "carlimit": ("car_limit", lambda v: set_carlimit(v), lambda: CL_N, "cars", CL_N_RANGE, CL_N_DEFAULT),
    "boardbridge": ("board_bridge_m", lambda v: set_boardbridge(v), lambda: BB_MARGIN, "m", BB_MARGIN_RANGE,
                    BB_MARGIN_DEFAULT),
''')
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))

q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
qn = "\r\n" if "\r\n" in t else "\n"
t = t.replace("\r\n", "\n")
a = t.index('    "carlimit": ("More cars",')
t = t[:a] + r'''    "boardbridge": ("Billboards near bridges", "Race offers can appear near a bridge, just not on or under it.",
                    "The game keeps race billboards away from every bridge, measuring from a big ball around the "
                    "whole bridge: a long bridge blocks billboards far around it (your 420 m bridge: 271 m from its "
                    "middle, both cliffs included).\n\nWith this, the distance is measured to the bridge itself (its "
                    "deck and piers seen from above), plus the margin below. Billboards still never stand on or "
                    "under a bridge, and a race still never ends on one."),
''' + t[a:]
o = '    "carlimit": ("Car limit", 8, "%.0f"),\n'
assert t.count(o) == 1
t = t.replace(o, o + '    "boardbridge": ("Margin", 5, "%.0f"),\n')
o = '    "carlimit": "How many cars the game can hold'
assert t.count(o) == 1
t = t.replace(o, '    "boardbridge": "How far from a bridge (its deck and piers, seen from above) a race billboard or a '
              'race finish must stay, in metres (0..60; 60 = the game\'s own margin).",\n' + o)
o = '("racereset", "nodamage", "boardkeep",'
if t.count(o) == 1:
    t = t.replace(o, '("racereset", "nodamage", "boardkeep", "boardbridge",')
else:
    print("NOTE: boardkeep box not found - boardbridge goes to Other extras")
open(q, "wb").write(t.replace("\n", qn).encode("utf-8"))
print("boardbridge written")
