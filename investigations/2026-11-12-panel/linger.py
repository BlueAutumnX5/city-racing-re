"""Q3 + Q4 (player 2026-11-13 modal): tyre smoke 40 % opaque, puffs 20 % bigger, 12 s (fades over the last 4 s); dirt
dust 12 s (fades over the last 11 s), colour unchanged. New extra `linger` (fade windows, dust life, pool recycling);
tyresmoke takes its opacity / size / life and needs linger."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")

def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old, s.count(old))
    s = s.replace(old, new)

rep('SM_A = 0.25                                      # player: "See through make it 25 percent" (dirt dust ~0.32)\n',
    'SM_A = 0.40                                      # 11-07 "make it 25 percent"; 11-13 modal: "Thicker (40% opaque)"\n'
    'SM_SIZE_K = 0.30                                 # puff size = [car+0x814c] x this (dirt dust 0.25; 11-13: "20% bigger")\n'
    'SM_SIZEK = SM_DATA + 0x0C                        # float SM_SIZE_K (was 4 spare bytes)\n')
rep("""        movss xmm1, dword ptr [edi+0x814c]
        mulss xmm1, dword ptr [{DUST_K:#x}]
        push {SM_RGBA:#x}
        push dword ptr [{SM_TMP:#x}]
        push dword ptr [{DUST_ARG2:#x}]""",
    """        movss xmm1, dword ptr [edi+0x814c]
        mulss xmm1, dword ptr [{SM_SIZEK:#x}]
        push {SM_RGBA:#x}
        push dword ptr [{SM_TMP:#x}]
        push dword ptr [{LG_SMOKE_LIFE:#x}]""")
rep("""    data = struct.pack("<3f", v["skid"], v["v"], v["dt"]) + bytes(4) + struct.pack("<4f", *SM_RGB, SM_A)""",
    """    data = struct.pack("<4f", v["skid"], v["v"], v["dt"], SM_SIZE_K) + struct.pack("<4f", *SM_RGB, SM_A)""")
rep("""         f"coloured {SM_RGB[0]:g} {SM_RGB[1]:g} {SM_RGB[2]:g} x daylight, alpha {SM_A:g}"),""",
    """         f"coloured {SM_RGB[0]:g} {SM_RGB[1]:g} {SM_RGB[2]:g} x daylight, alpha {SM_A:g}, size x{SM_SIZE_K:g}, "
         f"{LG_SMOKE_S:g} s (linger)"),""")

# the linger block goes BEFORE tyresmoke (tyresmoke's cave names LG_SMOKE_LIFE)
anchor = "# ---- tyresmoke: tyre smoke on asphalt (Milestone 3 #11"
block = r'''# ---- linger: dirt dust and tyre smoke hang in the air (player 2026-11-13: "make the tire smoke stays longer ... make the
# shipped dust/dirt road particles last longer too, to reflect real life"; modal: smoke 12 s fading over the last 4 s,
# dust 12 s fading over the last 11 s). Both are the dust particle 0x0041d650(pos, vel, size, LIFE, growth, rgba) ->
# record (0x60 bytes) +0x2c life, +0x30 age, +0x34 size (+ growth x dt), +0x40 rgba; pool of 256 in the particle
# manager 0x026c3500 (+0x6628, count +0xc628; visible list +0x6228 = 256 pointers, vertex buffer 0x4800 = 256 x 72).
# Its only callers: the stock dust 0x00439503 and tyresmoke's cave. The update 0x0041c580 fades alpha k = 1 - (age -
# life/2) / (life/2) after half the life (shared 0.5).
#   0x004394ed the stock dust's `fld [0x568594]` (the game's shared 2.0) -> fld LG_DUST_LIFE (12 s)
#   0x0041c68b..0x0041c6d4 (the fade + the colour copy) -> LG_FADE: life == LG_SMOKE_LIFE (12 s, one float step above
#     12.0, so it tells smoke from dust) fades over the last LG_SMOKE_FADE s, life == LG_DUST_LIFE over the last
#     LG_DUST_FADE s, anything else as stock (second half)
#   0x0041d656 `cmp eax,0x100; jae skip` (a full pool DROPPED new puffs: with 12 s lives one sliding car fills it in
#     ~6 s and puffs would stop at the wheels) -> LG_RECYC: full = the next slot in turn is re-used (oldest-ish), count
#     unchanged. A bigger pool (moving records, visible list, vertex buffer) is a later job.
LG_FADE = HL_VA + 0x1D900                        # .. +0x1D9A0
LG_RECYC = HL_VA + 0x1D9A0                       # .. +0x1D9E0
LG_DATA = HL_VA + 0x1D9E0                        # dust life, smoke life, dust fade, smoke fade, round-robin slot
LG_DUST_LIFE, LG_SMOKE_LIFE, LG_DUST_FADEA, LG_SMOKE_FADEA, LG_RR = (LG_DATA + 4 * i for i in range(5))
LG_DUST_S, LG_DUST_FADE = 12.0, 11.0
LG_SMOKE_S, LG_SMOKE_FADE = 12.0, 4.0
LG_SMOKE_BITS = struct.unpack("<I", struct.pack("<f", LG_SMOKE_S))[0] + 1   # one float step up: smoke's own key


def _linger():
    fade = _s2asm(f"""
        mov dword ptr [esi+0x50], eax
        mov dword ptr [esi+0x54], ecx
        mov dword ptr [esi+0x58], edx
        mov eax, dword ptr [esi+0x4c]
        mov dword ptr [esi+0x5c], eax
        movss xmm2, dword ptr [0x005682c4]
        movss dword ptr [esp+8], xmm2
        movss xmm0, dword ptr [esi+0x2c]
        mov eax, dword ptr [esi+0x2c]
        cmp eax, dword ptr [{LG_SMOKE_LIFE:#x}]
        je smoke
        cmp eax, dword ptr [{LG_DUST_LIFE:#x}]
        je dust
        mulss xmm0, dword ptr [0x005682f8]
        movaps xmm3, xmm0
        jmp have
    smoke:
        movss xmm3, dword ptr [{LG_SMOKE_FADEA:#x}]
        jmp start
    dust:
        movss xmm3, dword ptr [{LG_DUST_FADEA:#x}]
    start:
        subss xmm0, xmm3
    have:
        movss xmm1, dword ptr [esi+0x30]
        comiss xmm1, xmm0
        jbe done
        subss xmm1, xmm0
        divss xmm1, xmm3
        subss xmm2, xmm1
        movss dword ptr [esp+8], xmm2
    done:
        jmp 0x0041c6d4
    """, LG_FADE, LG_RECYC)
    recyc = _s2asm(f"""
        cmp eax, 0x100
        jb 0x0041d65d
        mov eax, dword ptr [{LG_RR:#x}]
        inc eax
        and eax, 0xff
        mov dword ptr [{LG_RR:#x}], eax
        fld dword ptr [esp+0x14]
        lea edx, [eax+eax*2]
        jmp 0x0041d66b
    """, LG_RECYC, LG_DATA)
    data = struct.pack("<fIff", LG_DUST_S, LG_SMOKE_BITS, LG_DUST_FADE, LG_SMOKE_FADE)
    return [
        (0x004394ED, bytes.fromhex("d90594855600"), b"\xd9\x05" + struct.pack("<I", LG_DUST_LIFE),
         f"dirt dust lives {LG_DUST_S:g} s (was the shared 2.0)"),
        (0x0041C68B, bytes.fromhex("f30f10462cf30f5905f8825600f30f104e300f2fc8f30f1015c4825600894650"
                                   "8b464c894e54895658f30f115424088946 5c7615f30f5cc8f30f5ec80f28c2"
                                   "f30f5cc1f30f11442408".replace(" ", "")),
         _s2jmp(0x0041C68B, LG_FADE, 0x0041C6D4 - 0x0041C68B),
         f"dust / smoke fade: dust over its last {LG_DUST_FADE:g} s, tyre smoke over its last {LG_SMOKE_FADE:g} s"),
        (0x0041D656, bytes.fromhex("3d000100007344"), _s2jmp(0x0041D656, LG_RECYC, 7),
         "dust pool full: re-use the next slot in turn instead of dropping the new puff"),
        (LG_FADE, bytes(len(fade)), fade, "linger: the fade cave"),
        (LG_RECYC, bytes(len(recyc)), recyc, "linger: the pool's re-use cave"),
        (LG_DATA, bytes(len(data) + 4), data + bytes(4), "linger: lives, fade windows, re-use slot"),
    ]


PATCHES["linger"] = _linger()

'''
rep(anchor, block + anchor)

rep('"birdcam", "mapicons", "hudkey", "waterlevel",', '"birdcam", "mapicons", "hudkey", "linger", "waterlevel",')
rep('"tyresmoke": ["hlsect"],', '"tyresmoke": ["hlsect", "linger"], "linger": ["hlsect"],')
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))

q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
a = t.index('    "tyresmoke": ("Tyre smoke on asphalt",')
t = t[:a] + r'''    "linger": ("Dust and smoke linger", "Dirt dust and tyre smoke hang in the air for 12 s.",
               "Real dust and tyre smoke hang in the air. Here both last 12 seconds instead of 2:\n\n"
               "- Dirt-road dust: fades slowly over 11 seconds, shipped colour.\n"
               "- Tyre smoke: stays thick for 8 seconds, then fades over 4.\n\n"
               "The game has room for 256 puffs. In a long slide with many cars the oldest puffs make room "
               "for new ones, so the smoke at your wheels never stops. Needed by Tyre smoke on asphalt."),
''' + t[a:]
o = '("hydrolock", "markskeep", "surfaces", "water", "bridgemarks", "tyresmoke", "waterlevel")'
assert t.count(o) == 1
t = t.replace(o, '("hydrolock", "markskeep", "surfaces", "water", "bridgemarks", "tyresmoke", "linger", "waterlevel")')
open(q, "wb").write(t.encode("utf-8"))
print("linger done")
