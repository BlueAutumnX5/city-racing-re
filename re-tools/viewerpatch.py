"""World editor side project, in its OWN copy (D:\\Projects Overflow\\City Racing Editor). Never touches the City Racing
RE install. Usage: viewerpatch.py [sx] [sy]   sx / sy = +1 or -1, the mouse's look direction.

Game.ini there: Editor mode=0, Game menu=0, Debug out=1, Windowed=1. That is the LIVING game (traffic, people, the
player's car parked) straight from launch with the free camera below; Editor mode=1 would be an empty world.
With crworld.dll beside game.exe (rust/crworld) this is the in-game editor; without it, the plain viewer.
  0x00456610 first calls cw_msg(hwnd, msg, wp, lp), nonzero stops the message
  0x00402f8b ends with cw_frame(camera); the mouse only looks while [LOOK] is set (the DLL: right button held)
  0x0042c5c4 end of the route overlay: cw_draw3d() in the world pass
  0x004250c2 after the debug overlay: cw_draw2d(hud)
  0x00426d14 the sun pin reads [PIN], not Editor mode; 0x0042c1e9, 0x0042c40e route overlay reach 150 -> OVR

The player's view distances come along (their idea, 11-06): racemod's `view` extra and what it needs are applied first,
so traffic stays visible as far as in the RE game. Every site is checked: a clash with a hook above stops the build.

Mouse look: with the DLL, [RAW] is set and the DLL adds Raw Input counts to MX / MY; the cursor is never moved. The message +
warp code below only runs for the plain viewer: it drops the first message after each warp, which at 20 fps lost 70 % of the
movement and delivered the rest in lumps (measured 11-06: 720 px gave 30 degrees instead of 103).

The free camera (mode 0, 0x00402f8b): a velocity in
camera space (+0x9ed8 x, +0x9edc y, +0x9ee0 z, friction 100/s, top speed 100) and two rotation rates (+0x9ee4 around
the camera's right axis, +0x9ee8 around world up). Those rates are NOT used: big mouse moves through them gave NaN
(player: black screen, overlay still up). The viewer keeps its own yaw + pitch and writes the aim point every frame.
A NaN camera restarts and skips that frame's movement, whose matrix is already bad. The new section adds:
  0x00456610 WndProc entry: key table, mouse deltas, focus
  0x00402f8b always the free camera; WASD / E Q / Shift add to the velocity,
             the mouse + arrows set yaw and pitch, holding T moves the sky's phase (Editor mode pins it: 0x00426d29, 0x00426d37 now read ours)
  0x00403200, 0x0040321d top speed from a variable (Shift); 0x004032fd, 0x0040331a rotation limit 2 -> 30 rad/s
  0x0040264c the overlay's switch is H, not Debug out (which keeps F, G, Insert and Esc)
"""
import hashlib, os, re, struct, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from keystone import Ks, KS_ARCH_X86, KS_MODE_32
from pdis import data, rd
import racemod

DST = r"D:\Projects Overflow\City Racing Editor"
sx = float(sys.argv[1]) if len(sys.argv) > 1 else 1.0
sy = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
assert hashlib.sha256(data).hexdigest()[:16].upper() == "8CEEB06A2C629D8E"

BASE = 0x02701000
SIZE = 0x10000
LOADLIB, GETPROC, SETCURSOR = 0x0056805C, 0x00568060, 0x005681DC
KEYS = BASE + 0x1000                              # 256 bytes
V = BASE + 0x800
names = "ACT MX MY LX LY WARP SHOW INIT CUR MSET CX CY SHOWCUR GSM LOOK PIN CWMSG CWFRAME CWD3 CWD2 RAW GRID".split()     # rust/crworld/src/game.rs reads V_ indexes
A = {n: V + 4 * i for i, n in enumerate(names)}
F = V + 0x80
floats = dict(ACC=200.0, ACCB=900.0, VMAX=60.0, VMAXB=250.0, MAXNOW=60.0, AMAX=30.0, TRATE=83333.0, SENS=0.0025,
              SX=sx, SY=sy, YAW=0.0, PITCH=0.0, PMAX=1.4, PMIN=-1.4, R100=100.0, FLOOR=1.5, HNOW=0.0, PHASE=1000000.0, PHASE2=2000000.0, M1=1000000.0, M2=2000000.0, OVR=300.0)
A.update({n: F + 4 * i for i, n in enumerate(floats)})
S_USER, S_SC, S_GSM = V + 0x100, V + 0x110, V + 0x120
S_DLL, S_INIT, S_MSG, S_FRAME, S_D3, S_D2 = V + 0x140, V + 0x150, V + 0x160, V + 0x170, V + 0x180, V + 0x190
K = {c: KEYS + ord(c) for c in "WASDQET"}
SHIFT = KEYS + 0x10


def fly(key, off, op):
    return f"""
        cmp byte ptr [{K[key]:#x}], 0
        je skip_{key}
        movss xmm3, dword ptr [esi+{off:#x}]
        {op} xmm3, xmm2
        movss dword ptr [esi+{off:#x}], xmm3
    skip_{key}:"""


wnd = f"""
        mov eax, dword ptr [{A['CWMSG']:#x}]
        test eax, eax
        jz w_std
        push dword ptr [esp+0x10]
        push dword ptr [esp+0x10]
        push dword ptr [esp+0x10]
        push dword ptr [esp+0x10]
        call eax
        add esp, 0x10
        test eax, eax
        jz w_std
        xor eax, eax
        ret 0x10
    w_std:
        mov eax, dword ptr [esp+8]
        cmp eax, 0x100
        je w_dn
        cmp eax, 0x101
        je w_up
        cmp eax, 0x200
        je w_mv
        cmp eax, 0x1c
        je w_act
    w_go:
        mov eax, dword ptr [esp+8]
        sub esp, 8
        jmp 0x00456617
    w_dn:
        mov eax, dword ptr [esp+0xc]
        and eax, 0xff
        mov byte ptr [eax+{KEYS:#x}], 1
        cmp eax, 0x48
        jne w_go
        test dword ptr [esp+0x10], 0x40000000
        jnz w_go
        xor dword ptr [{A['SHOW']:#x}], 1
        jmp w_go
    w_up:
        mov eax, dword ptr [esp+0xc]
        and eax, 0xff
        mov byte ptr [eax+{KEYS:#x}], 0
        jmp w_go
    w_mv:
        cmp dword ptr [{A['RAW']:#x}], 0
        jne w_go
        movsx ecx, word ptr [esp+0x10]
        movsx edx, word ptr [esp+0x12]
        cmp dword ptr [{A['WARP']:#x}], 0
        jne w_base
        mov eax, ecx
        sub eax, dword ptr [{A['LX']:#x}]
        add dword ptr [{A['MX']:#x}], eax
        mov eax, edx
        sub eax, dword ptr [{A['LY']:#x}]
        add dword ptr [{A['MY']:#x}], eax
    w_base:
        mov dword ptr [{A['LX']:#x}], ecx
        mov dword ptr [{A['LY']:#x}], edx
        mov dword ptr [{A['WARP']:#x}], 0
        jmp w_go
    w_act:
        mov eax, dword ptr [esp+0xc]
        mov dword ptr [{A['ACT']:#x}], eax
        test eax, eax
        jnz w_go
        mov ecx, 256
    w_clr:
        mov byte ptr [ecx+{KEYS - 1:#x}], 0
        dec ecx
        jnz w_clr
        jmp w_go
"""

frame = f"""
        mov dword ptr [esi+0x9ed0], 0
        movss xmm0, dword ptr [esi+0x70]
        addss xmm0, dword ptr [esi+0x74]
        addss xmm0, dword ptr [esi+0x78]
        addss xmm0, dword ptr [esi+0x7c]
        addss xmm0, dword ptr [esi+0x80]
        addss xmm0, dword ptr [esi+0x84]
        ucomiss xmm0, xmm0
        jp f_reset
        cmp dword ptr [{A['INIT']:#x}], 0
        jne f_ready
    f_reset:
        mov dword ptr [esi+0x9ed8], 0
        mov dword ptr [esi+0x9edc], 0
        mov dword ptr [esi+0x9ee0], 0
        mov dword ptr [esi+0x9ee4], 0
        mov dword ptr [esi+0x9ee8], 0
        mov dword ptr [esi+0x70], 0x43610000
        mov dword ptr [esi+0x74], 0x41f00000
        mov dword ptr [esi+0x78], 0xc4390000
        mov dword ptr [esi+0x7c], 0x43610000
        mov dword ptr [esi+0x80], 0x41f00000
        mov dword ptr [esi+0x84], 0xc4200000
        mov dword ptr [esi+0x88], 0
        mov dword ptr [esi+0x8c], 0x3f800000
        mov dword ptr [esi+0x90], 0
        mov dword ptr [{A['YAW']:#x}], 0
        mov dword ptr [{A['PITCH']:#x}], 0
        mov dword ptr [{A['MX']:#x}], 0
        mov dword ptr [{A['MY']:#x}], 0
        cmp dword ptr [{A['INIT']:#x}], 0
        jne 0x004046bd
        mov dword ptr [{A['INIT']:#x}], 1
        push edi
        push {S_USER:#x}
        call dword ptr [{LOADLIB:#x}]
        mov edi, eax
        push {S_SC:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        mov dword ptr [{A['SHOWCUR']:#x}], eax
        push {S_GSM:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        mov edi, eax
        push 0
        call edi
        sar eax, 1
        mov dword ptr [{A['CX']:#x}], eax
        push 1
        call edi
        sar eax, 1
        mov dword ptr [{A['CY']:#x}], eax
        push {S_DLL:#x}
        call dword ptr [{LOADLIB:#x}]
        test eax, eax
        jz f_nodll
        mov edi, eax
        push {S_INIT:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        test eax, eax
        jz f_nodll
        push {V:#x}
        call eax
        add esp, 4
        push {S_FRAME:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        mov dword ptr [{A['CWFRAME']:#x}], eax
        push {S_D3:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        mov dword ptr [{A['CWD3']:#x}], eax
        push {S_D2:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        mov dword ptr [{A['CWD2']:#x}], eax
        push {S_MSG:#x}
        push edi
        call dword ptr [{GETPROC:#x}]
        mov dword ptr [{A['CWMSG']:#x}], eax
    f_nodll:
        pop edi
    f_ready:
        lea eax, [esi+0x70]
        push eax
        mov ecx, 0x012d0ce0
        call 0x0042b9c0
        fadd dword ptr [{A['FLOOR']:#x}]
        fstp dword ptr [{A['HNOW']:#x}]
        movss xmm3, dword ptr [{A['HNOW']:#x}]
        subss xmm3, dword ptr [esi+0x74]
        xorps xmm2, xmm2
        comiss xmm3, xmm2
        jbe f_above
        movss xmm2, dword ptr [esi+0x74]
        addss xmm2, xmm3
        movss dword ptr [esi+0x74], xmm2
        movss xmm2, dword ptr [esi+0x80]
        addss xmm2, xmm3
        movss dword ptr [esi+0x80], xmm2
    f_above:
        movss xmm0, dword ptr [esp+0x1c]
        movss xmm2, dword ptr [{A['ACC']:#x}]
        movss xmm3, dword ptr [{A['VMAX']:#x}]
        cmp byte ptr [{SHIFT:#x}], 0
        je f_speed
        movss xmm2, dword ptr [{A['ACCB']:#x}]
        movss xmm3, dword ptr [{A['VMAXB']:#x}]
    f_speed:
        movss dword ptr [{A['MAXNOW']:#x}], xmm3
        mulss xmm2, xmm0
        {fly('W', 0x9EE0, 'addss')}
        {fly('S', 0x9EE0, 'subss')}
        {fly('D', 0x9ED8, 'addss')}
        {fly('A', 0x9ED8, 'subss')}
        {fly('E', 0x9EDC, 'addss')}
        {fly('Q', 0x9EDC, 'subss')}
        cmp byte ptr [{K['T']:#x}], 0
        je f_mouse
        movss xmm3, dword ptr [{A['TRATE']:#x}]
        mulss xmm3, xmm0
        addss xmm3, dword ptr [{A['PHASE']:#x}]
        comiss xmm3, dword ptr [{A['M2']:#x}]
        jb f_time
        subss xmm3, dword ptr [{A['M2']:#x}]
    f_time:
        movss dword ptr [{A['PHASE']:#x}], xmm3
        addss xmm3, dword ptr [{A['M1']:#x}]
        movss dword ptr [{A['PHASE2']:#x}], xmm3
    f_mouse:
        cmp dword ptr [{A['ACT']:#x}], 0
        je f_away
        cmp dword ptr [{A['LOOK']:#x}], 0
        je f_away
        cmp dword ptr [{A['CUR']:#x}], 0
        jne f_hid
        mov dword ptr [{A['CUR']:#x}], 1
        push 0
        call dword ptr [{A['SHOWCUR']:#x}]
        mov dword ptr [{A['WARP']:#x}], 1
    f_hid:
        cmp byte ptr [{KEYS + 0x25:#x}], 0
        je f_ar1
        sub dword ptr [{A['MX']:#x}], 4
    f_ar1:
        cmp byte ptr [{KEYS + 0x27:#x}], 0
        je f_ar2
        add dword ptr [{A['MX']:#x}], 4
    f_ar2:
        cmp byte ptr [{KEYS + 0x26:#x}], 0
        je f_ar3
        sub dword ptr [{A['MY']:#x}], 3
    f_ar3:
        cmp byte ptr [{KEYS + 0x28:#x}], 0
        je f_ar4
        add dword ptr [{A['MY']:#x}], 3
    f_ar4:
        mov eax, dword ptr [{A['MX']:#x}]
        or eax, dword ptr [{A['MY']:#x}]
        jz f_look
        cvtsi2ss xmm2, dword ptr [{A['MX']:#x}]
        mulss xmm2, dword ptr [{A['SENS']:#x}]
        mulss xmm2, dword ptr [{A['SX']:#x}]
        addss xmm2, dword ptr [{A['YAW']:#x}]
        movss dword ptr [{A['YAW']:#x}], xmm2
        cvtsi2ss xmm2, dword ptr [{A['MY']:#x}]
        mulss xmm2, dword ptr [{A['SENS']:#x}]
        mulss xmm2, dword ptr [{A['SY']:#x}]
        movss xmm3, dword ptr [{A['PITCH']:#x}]
        subss xmm3, xmm2
        comiss xmm3, dword ptr [{A['PMAX']:#x}]
        jbe f_p1
        movss xmm3, dword ptr [{A['PMAX']:#x}]
    f_p1:
        comiss xmm3, dword ptr [{A['PMIN']:#x}]
        jae f_p2
        movss xmm3, dword ptr [{A['PMIN']:#x}]
    f_p2:
        movss dword ptr [{A['PITCH']:#x}], xmm3
        mov dword ptr [{A['MX']:#x}], 0
        mov dword ptr [{A['MY']:#x}], 0
        cmp dword ptr [{A['RAW']:#x}], 0
        jne f_look
        mov dword ptr [{A['WARP']:#x}], 1
        push dword ptr [{A['CY']:#x}]
        push dword ptr [{A['CX']:#x}]
        call dword ptr [{SETCURSOR:#x}]
        jmp f_look
    f_away:
        mov dword ptr [{A['MX']:#x}], 0
        mov dword ptr [{A['MY']:#x}], 0
        cmp dword ptr [{A['CUR']:#x}], 0
        je f_look
        mov dword ptr [{A['CUR']:#x}], 0
        push 1
        call dword ptr [{A['SHOWCUR']:#x}]
    f_look:
        fld dword ptr [{A['PITCH']:#x}]
        fsincos
        fld dword ptr [{A['YAW']:#x}]
        fsincos
        fld dword ptr [{A['R100']:#x}]
        fmul st(3), st(0)
        fmul st(4), st(0)
        fstp st(0)
        fld st(0)
        fmul st(0), st(3)
        fadd dword ptr [esi+0x78]
        fstp dword ptr [esi+0x84]
        fstp st(0)
        fmul st(0), st(1)
        fadd dword ptr [esi+0x70]
        fstp dword ptr [esi+0x7c]
        fstp st(0)
        fadd dword ptr [esi+0x74]
        fstp dword ptr [esi+0x80]
        mov eax, dword ptr [{A['CWFRAME']:#x}]
        test eax, eax
        jz f_out
        push esi
        call eax
        add esp, 4
    f_out:
        jmp 0x00402f99
"""

draw3 = f"""
        mov eax, dword ptr [{A['CWD3']:#x}]
        test eax, eax
        jz d3_go
        call eax
    d3_go:
        pop edi
        pop esi
        pop ebp
        pop ebx
        add esp, 0x84
        ret
"""

draw2 = f"""
        mov eax, dword ptr [{A['CWD2']:#x}]
        test eax, eax
        jz d2_go
        push dword ptr [esi+0x28270]
        call eax
        add esp, 4
    d2_go:
        cmp dword ptr [0x012d0c90], 0
        jmp 0x004250c9
"""

# Surfaces (rust/crworld/src/texpaint.rs): each wheel's friction, set per frame at 0x00439b9f, times the grip of its cell.
# No grid yet = stock. The same cave goes into the RE game as racemod's `surfaces` extra.
SURF = BASE + 0x2000
SURF_TABLE = BASE + 0x2100
SURF_K = BASE + 0x2140
# keeplinks (2026-11-08, World Editor tool 9): the game keeps the AI traffic links saved in the map, as racemod's
# `keeplinks` extra does in the RE game (the same code, assembled here)
KEEP = BASE + 0x2200
surf = f"""
        cmp dword ptr [{A['GRID']:#x}], 0
        je s_out
        movss xmm1, dword ptr [eax+0x10]
        addss xmm1, dword ptr [{SURF_K:#x}]
        mulss xmm1, dword ptr [{SURF_K + 4:#x}]
        cvttss2si ecx, xmm1
        movss xmm1, dword ptr [{SURF_K:#x}]
        subss xmm1, dword ptr [eax+0x18]
        mulss xmm1, dword ptr [{SURF_K + 4:#x}]
        cvttss2si edx, xmm1
        cmp ecx, 600
        jae s_out
        cmp edx, 600
        jae s_out
        imul edx, edx, 600
        add edx, ecx
        add edx, dword ptr [{A['GRID']:#x}]
        movzx edx, byte ptr [edx]
        and edx, 15
        mulss xmm0, dword ptr [edx*4+{SURF_TABLE:#x}]
    s_out:
        movss dword ptr [eax+0xe4], xmm0
        jmp 0x00439ba7
"""

ks = Ks(KS_ARCH_X86, KS_MODE_32)
code_s = bytes(ks.asm(surf, SURF)[0])
assert len(code_s) < SURF_TABLE - SURF
code_w = bytes(ks.asm(wnd, BASE)[0])
FR = BASE + ((len(code_w) + 0x1F) & ~0xF)
code_f = bytes(ks.asm(frame, FR)[0])
D3 = FR + ((len(code_f) + 0x1F) & ~0xF)
code_d3 = bytes(ks.asm(draw3, D3)[0])
D2 = D3 + ((len(code_d3) + 0x1F) & ~0xF)
code_d2 = bytes(ks.asm(draw2, D2)[0])
assert D2 + len(code_d2) < V, hex(D2 + len(code_d2))

sec = bytearray(SIZE)
sec[:len(code_w)] = code_w
sec[FR - BASE:FR - BASE + len(code_f)] = code_f
sec[D3 - BASE:D3 - BASE + len(code_d3)] = code_d3
sec[D2 - BASE:D2 - BASE + len(code_d2)] = code_d2
for n, v in floats.items():
    struct.pack_into("<f", sec, A[n] - BASE, v)
sec[SURF - BASE:SURF - BASE + len(code_s)] = code_s
code_k = racemod.keeplinks_code(KEEP, KEEP + 0x100)
sec[KEEP - BASE:KEEP - BASE + len(code_k)] = code_k
struct.pack_into("<16f", sec, SURF_TABLE - BASE, *[1.0] * 16)
struct.pack_into("<2f", sec, SURF_K - BASE, 1200.0, 0.25)
struct.pack_into("<I", sec, A["ACT"] - BASE, 1)
struct.pack_into("<I", sec, A["SHOW"] - BASE, 1)
struct.pack_into("<I", sec, A["WARP"] - BASE, 1)       # the first mouse message only sets the start point
struct.pack_into("<I", sec, A["LOOK"] - BASE, 1)       # plain viewer: the mouse always looks (cw_init clears it)
struct.pack_into("<I", sec, A["PIN"] - BASE, 1)        # the sun stays where T puts it
for a, t in ((S_USER, b"user32.dll"), (S_SC, b"ShowCursor"), (S_GSM, b"GetSystemMetrics"), (S_DLL, b"crworld.dll"),
             (S_INIT, b"cw_init"), (S_MSG, b"cw_msg"), (S_FRAME, b"cw_frame"), (S_D3, b"cw_draw3d"), (S_D2, b"cw_draw2d")):
    sec[a - BASE:a - BASE + len(t)] = t

if os.environ.get("VIEW_TRAFFIC"):                      # tests: spawn,despawn,render in metres
    racemod.set_traffic(*[float(v) for v in os.environ["VIEW_TRAFFIC"].split(",")])
exe = bytearray(data)
# 2026-11-12: tallland (land collision to 241 m, no GetExactAltitude MessageBox), linkpath (A* + the box lookup follow the
# saved links and keep levels apart; needs the keeplinks hook above) and objup (StaticObjects.obj 'Object up direction:'
# = roll). racemod.RELOCATABLE builds the RE game's very same code at a cave address: here that is this exe's own .crvw.
VIEW_SET = ["slack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein", "spawnreach", "view",
            "tallland", "linkpath", "objup", "natureobj", "plantseed"]
# 2026-11-19 natureobj: rocks + trees that are objects (the editor's 'take a generated plant') are drawn
# 2026-11-20 plantseed: a generated rock / tree takes its look from its own cell (taking one no longer re-rolls the others)
VIEW_CAVE = {"tallland": BASE + 0x2400, "linkpath": BASE + 0x2600, "objup": BASE + 0x2E00,
             "natureobj": BASE + 0x3000, "plantseed": BASE + 0x3040}   # 0x100, 0x700, 0x200, 0x40, 0x80
assert KEEP + 0x100 <= VIEW_CAVE["tallland"] and VIEW_CAVE["tallland"] + 0x100 <= VIEW_CAVE["linkpath"] \
    and VIEW_CAVE["linkpath"] + 0x700 <= VIEW_CAVE["objup"] and VIEW_CAVE["objup"] + 0x200 <= VIEW_CAVE["natureobj"] \
    and VIEW_CAVE["natureobj"] + 0x40 <= VIEW_CAVE["plantseed"] and VIEW_CAVE["plantseed"] + 0x80 <= BASE + SIZE
for name in [x for x in racemod.ORDER_FIRST if x in VIEW_SET] + [x for x in VIEW_SET if x not in racemod.ORDER_FIRST]:
    edits = racemod.RELOCATABLE[name](VIEW_CAVE[name]) if name in racemod.RELOCATABLE else racemod.PATCHES[name]
    for va_, orig, new, why in edits:
        if BASE <= va_ < BASE + SIZE:                   # a cave in this exe's own section
            assert name in VIEW_CAVE and VIEW_CAVE[name] <= va_ and va_ + len(new) <= VIEW_CAVE[name] + {
                "tallland": 0x100, "linkpath": 0x700, "objup": 0x200, "natureobj": 0x40, "plantseed": 0x80}[name], (name, hex(va_))
            assert sec[va_ - BASE:va_ - BASE + len(new)] == orig, (name, hex(va_), why)
            sec[va_ - BASE:va_ - BASE + len(new)] = new
            continue
        found = racemod.put(exe, va_, orig, new)
        assert found is None, (name, hex(va_), why)
n = struct.unpack_from("<I", exe, 0x3C)[0]
secs = struct.unpack_from("<H", exe, n + 6)[0]
opt = struct.unpack_from("<H", exe, n + 20)[0]
hdr = n + 24 + opt
table = [struct.unpack_from("<8sIIII", exe, hdr + 40 * i) for i in range(secs)]


def off(v):
    r = v - 0x400000
    for nm, vs, va, rs, rp in table:
        if va <= r < va + rs:
            return rp + r - va
    raise ValueError(hex(v))


def patch(va, old, new):
    o = off(va)
    assert exe[o:o + len(old) // 2] == bytes.fromhex(old), hex(va)
    exe[o:o + len(new)] = new


def jmp(frm, to, size):
    return b"\xe9" + struct.pack("<i", to - (frm + 5)) + b"\x90" * (size - 5)


def addr(v):
    return struct.pack("<I", v)


patch(0x456610, "8b44240883ec08", jmp(0x456610, BASE, 7))
patch(0x402F8B, "8b86d09e00003bc3", jmp(0x402F8B, FR, 8))
patch(0x403202, "e8825600", addr(A["MAXNOW"]))
patch(0x403221, "e8825600", addr(A["MAXNOW"]))
patch(0x4032FF, "94855600", addr(A["AMAX"]))
patch(0x40331E, "94855600", addr(A["AMAX"]))
patch(0x439B9F, "f30f1180e4000000", jmp(0x439B9F, SURF, 8))
patch(0x42BE3F, "8d72ff8d4a01", jmp(0x42BE3F, KEEP, 6))
patch(0x402FAD, "7417", b"\xeb\x17")               # the game's own A = forward and Z = back (flags 0x12d0c30/34) fought WASD
patch(0x402FCC, "741b", b"\xeb\x1b")
patch(0x426D2D, "88935600", addr(A["PHASE"]))
patch(0x426D3B, "84935600", addr(A["PHASE2"]))
patch(0x40264C, "900c2d01", addr(A["SHOW"]))
patch(0x426D14, "a80c2d01", addr(A["PIN"]))
patch(0x42C5C4, "5f5e5d5b81c484000000c3", jmp(0x42C5C4, D3, 11))
patch(0x4250C2, "833d900c2d0100", jmp(0x4250C2, D2, 7))
reach = [m.start() for m in re.finditer(bytes.fromhex("d9053c955600"), exe[off(0x42C160):off(0x42C5D0)])]
assert len(reach) == 2, reach
for r in reach:
    exe[off(0x42C160) + r + 2:off(0x42C160) + r + 6] = addr(A["OVR"])

# the new section, after the certificate-free tail, on its own file alignment
raw = (len(exe) + 0x1FF) & ~0x1FF
exe += bytes(raw - len(exe)) + bytes(sec)
last = table[-1]
va = BASE - 0x400000
assert va == (last[2] + last[1] + 0xFFF) & ~0xFFF, hex(va)
assert hdr + 40 * (secs + 1) <= table[0][4]
struct.pack_into("<8sIIIIIIHHI", exe, hdr + 40 * secs, b".crvw\0\0\0", SIZE, va, SIZE, raw, 0, 0, 0, 0, 0xE0000060)
struct.pack_into("<H", exe, n + 6, secs + 1)
struct.pack_into("<I", exe, n + 80, va + SIZE)
struct.pack_into("<I", exe, n + 88, 0)                # no PE checksum

p = os.environ.get("VIEWER_OUT") or os.path.join(DST, "game.exe")   # VIEWER_OUT: a dry build elsewhere
with open(p, "wb") as f:
    f.write(exe)
print(f"editor exe built: {len(code_w)} + {len(code_f)} + {len(code_d3)} + {len(code_d2)} bytes of code, sha256 {hashlib.sha256(exe).hexdigest()[:16].upper()}")
print("addresses:", {k: hex(A[k]) for k in ("PHASE", "SHOW", "CUR")}, "keys", hex(KEYS))
