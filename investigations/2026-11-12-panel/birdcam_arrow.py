"""birdcam: the race arrow in the bird's-eye view looks as in the chase views (player 2026-11-12 modal "Like in the other
views"). The arrow (0x0045ea60) sits at a camera-space point and is aimed by 0x00454df0(pos edx; target, up) at the
smoothed route point with world up. In the bird view the camera looks 47 deg down, so the arrow showed its top.
The call at 0x0045ed3c goes through BA_CAVE: the arrow's direction is written in a LEVEL camera frame (right, world up,
level forward) and put back in the real camera frame (right, up, forward of the inverse view at cam+0xd4), with the
real camera up; the height difference is taken from the car's height (+ BC_HIGH), not from the camera 15 m up."""
import io
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:70], t.count(a))
    t = t.replace(a, b)


rep("BC_EXIT = HL_VA + 0x1CA00                        # .. +0x1CB00 the chase camera's exit (MI_CAVE follows)\n",
    "BC_EXIT = HL_VA + 0x1CA00                        # .. +0x1CB00 the chase camera's exit (MI_CAVE follows)\n"
    "BA_CAVE = HL_VA + 0x1D200                        # .. +0x1D300 the race arrow in the bird view (free gap after camfix)\n"
    "BA_T = HL_VA + 0x1D300                           # vec3: the arrow's new aim point\n")

rep('''    back, high, lead = bird_geometry()
    data = struct.pack("<IIIffff", 0, 0, 0, -back, high, lead, 0.01)
''', '''    arrow = _s2asm(f"""
        mov eax, dword ptr [0x02610010]
        test eax, eax
        jz stock
        cmp dword ptr [eax+0x9ed0], 3
        jne stock
        cmp dword ptr [{BC_ON:#x}], 0
        je stock
        push esi
        push edi
        lea edi, [eax+0xd4]
        mov esi, dword ptr [esp+0xc]
        movss xmm0, dword ptr [esi]
        subss xmm0, dword ptr [edx]
        movss xmm1, dword ptr [esi+4]
        subss xmm1, dword ptr [edx+4]
        addss xmm1, dword ptr [{BC_HIGH:#x}]
        movss xmm2, dword ptr [esi+8]
        subss xmm2, dword ptr [edx+8]
        movss xmm3, dword ptr [edi]
        mulss xmm3, xmm0
        movss xmm4, dword ptr [edi+4]
        mulss xmm4, xmm1
        addss xmm3, xmm4
        movss xmm4, dword ptr [edi+8]
        mulss xmm4, xmm2
        addss xmm3, xmm4
        movss xmm5, dword ptr [edi+0x20]
        movss xmm6, dword ptr [edi+0x28]
        movaps xmm4, xmm5
        mulss xmm4, xmm5
        movaps xmm7, xmm6
        mulss xmm7, xmm6
        addss xmm4, xmm7
        comiss xmm4, dword ptr [{BC_EPS:#x}]
        jb back
        sqrtss xmm4, xmm4
        mulss xmm5, xmm0
        mulss xmm6, xmm2
        addss xmm5, xmm6
        divss xmm5, xmm4
        mov esi, {BA_T:#x}
        movss xmm0, dword ptr [edi]
        mulss xmm0, xmm3
        movss xmm2, dword ptr [edi+0x10]
        mulss xmm2, xmm1
        addss xmm0, xmm2
        movss xmm2, dword ptr [edi+0x20]
        mulss xmm2, xmm5
        addss xmm0, xmm2
        addss xmm0, dword ptr [edx]
        movss dword ptr [esi], xmm0
        movss xmm0, dword ptr [edi+4]
        mulss xmm0, xmm3
        movss xmm2, dword ptr [edi+0x14]
        mulss xmm2, xmm1
        addss xmm0, xmm2
        movss xmm2, dword ptr [edi+0x24]
        mulss xmm2, xmm5
        addss xmm0, xmm2
        addss xmm0, dword ptr [edx+4]
        movss dword ptr [esi+4], xmm0
        movss xmm0, dword ptr [edi+8]
        mulss xmm0, xmm3
        movss xmm2, dword ptr [edi+0x18]
        mulss xmm2, xmm1
        addss xmm0, xmm2
        movss xmm2, dword ptr [edi+0x28]
        mulss xmm2, xmm5
        addss xmm0, xmm2
        addss xmm0, dword ptr [edx+8]
        movss dword ptr [esi+8], xmm0
        lea eax, [edi+0x10]
        pop edi
        pop esi
        push eax
        push {BA_T:#x}
        call 0x00454df0
        ret 8
    back:
        pop edi
        pop esi
    stock:
        jmp 0x00454df0
    """, BA_CAVE, BA_T)
    back, high, lead = bird_geometry()
    data = struct.pack("<IIIffff", 0, 0, 0, -back, high, lead, 0.01)
''')

rep('''        (BC_STAMP, bytes(len(data)), data,
''', '''        (0x0045ED3C, b"\\xe8" + struct.pack("<i", 0x00454DF0 - 0x0045ED41),
         b"\\xe8" + struct.pack("<i", BA_CAVE - 0x0045ED41), "race arrow: aimed through the bird's-eye arrow cave"),
        (BA_CAVE, bytes(len(arrow)), arrow, f"bird's-eye race arrow cave ({len(arrow)} bytes)"),
        (BA_T, bytes(12), bytes(12), "bird's-eye race arrow: its aim point"),
        (BC_STAMP, bytes(len(data)), data,
''')
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("arrow done")
