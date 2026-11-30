r"""patch_resetguard.py (2026-11-22): keeplinks - a reset next to a LONE traffic point no longer divides by zero.
The player's crash 2026-11-22 00:33:59 (0xC0000094 at game.exe+0x3e0f7, upside down, R): the reset 0x0043df30 asks
0x0042c5d0(3, car pos, 200) for the nearest traffic box and faces the car at a random one of its links,
rand() % [box+0x20]; the player's map has two boxes with no links (cells 308917 at (871.5, 20.5, -857.8), 3.4 m from
the crash, and 98360 at (1043.3, 48.4, 546.1); the factory map has none). Atomic; the temp file must IMPORT first."""
import os
import py_compile
import shutil
import subprocess
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
HERE = os.path.dirname(os.path.abspath(__file__))
s = open(PATH, encoding="utf-8").read()
if "RS_CAVE" in s:
    sys.exit("already patched")
a = '''PATCHES["keeplinks"] = [
    (0x0042BE3F, bytes.fromhex("8d72ff8d4a01"), _s2jmp(0x0042BE3F, KL_CAVE, 6),
     "AI traffic links: the game keeps the links saved in the map (World Editor tool 9) instead of linking every touching box"),
    (KL_CAVE, bytes(len(_kl)), _kl, f"keeplinks cave ({len(_kl)} bytes)"),
]
'''
b = '''# 2026-11-22 the player's crash (0xC0000094 integer divide by zero at 0x0043e0f7: "sixth gear while upside down and gas
# to metal, and press reset"): the reset 0x0043df30 (esi = car) takes the nearest traffic box 0x0042c5d0(3, car+0xa18,
# 200) and faces the car at a random one of its links, `rand() % byte [box+0x20]` - with the saved links kept, a box can
# have NONE (the player's map: cells 308917 at (871.5, 20.5, -857.8), 3.4 m from the crash, and 98360; the factory map
# has none). 0x0043e0f2..0x0043e0fd -> RS_CAVE: links -> as before; no links -> the car still goes onto that box,
# facing the way it pointed: a stand-in box RS_NODE = the box + 4 m x the car's forward (x, z) (+0x20 / +0x28) + 1 cm
# (never the very same point, even nose-up). 0x0043c280 then places it as for any other box.
RS_CAVE = HL_VA + 0x1D420                        # .. +0x1D4E0 (free: after BA_T's vec3 at 0x1D400, before NO_CAVE)
RS_NODE = HL_VA + 0x1D4E0                        # .. +0x1D4F0 the stand-in box: +4 x, +8 y, +0xc z (written at run time)
RS_K = HL_VA + 0x1D4F0                           # 4.0 m ahead, 0.01 m nudge (.. +0x1D4F8)
_rs = _s2asm(f"""
        movzx ecx, byte ptr [edi+0x20]
        test ecx, ecx
        jz lone
        cdq
        idiv ecx
        mov edi, dword ptr [edi+edx*4+0x10]
        jmp 0x0043e0fd
    lone:
        sub esp, 0x10
        movups xmmword ptr [esp], xmm1
        movss xmm1, dword ptr [{RS_K:#x}]
        movss xmm0, dword ptr [esi+0x20]
        mulss xmm0, xmm1
        addss xmm0, dword ptr [edi+4]
        movss dword ptr [{RS_NODE + 4:#x}], xmm0
        movss xmm0, dword ptr [edi+8]
        movss dword ptr [{RS_NODE + 8:#x}], xmm0
        movss xmm0, dword ptr [esi+0x28]
        mulss xmm0, xmm1
        addss xmm0, dword ptr [edi+0xc]
        addss xmm0, dword ptr [{RS_K + 4:#x}]
        movss dword ptr [{RS_NODE + 0xc:#x}], xmm0
        movups xmm1, xmmword ptr [esp]
        add esp, 0x10
        mov edi, {RS_NODE:#x}
        jmp 0x0043e0fd
""", RS_CAVE, RS_NODE)
assert HL_VA + 0x1D40C <= RS_CAVE and RS_K + 8 <= HL_VA + 0x1D600     # BA_T's end .. NO_CAVE (both defined further down)
PATCHES["keeplinks"] = [
    (0x0042BE3F, bytes.fromhex("8d72ff8d4a01"), _s2jmp(0x0042BE3F, KL_CAVE, 6),
     "AI traffic links: the game keeps the links saved in the map (World Editor tool 9) instead of linking every touching box"),
    (KL_CAVE, bytes(len(_kl)), _kl, f"keeplinks cave ({len(_kl)} bytes)"),
    (0x0043E0F2, bytes.fromhex("0fb64f2099f7f98b7c9710"), _s2jmp(0x0043E0F2, RS_CAVE, 11),
     "reset next to a traffic box with no links: no divide by zero, the car faces the way it pointed"),
    (RS_CAVE, bytes(len(_rs)), _rs, f"reset guard cave ({len(_rs)} bytes)"),
    (RS_NODE, bytes(24), bytes(16) + struct.pack("<2f", 4.0, 0.01), "reset guard: the stand-in box, 4 m, 1 cm"),
]
'''
assert s.count(a) == 1
s = s.replace(a, b)
shutil.copy2(PATH, os.path.join(HERE, "racemod.py.before-resetguard"))
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
chk = subprocess.run([sys.executable, "-c",
                      "import importlib.util as u, importlib.machinery as mc, sys; "
                      "sys.path.insert(0, r'D:\\Projects Overflow\\City Racing Work'); "
                      f"ld = mc.SourceFileLoader('racemod_try', r'{tmp}'); sp = u.spec_from_loader('racemod_try', ld); "
                      "m = u.module_from_spec(sp); ld.exec_module(m); print('imports OK', len(m.PATCHES['keeplinks']))"],
                     capture_output=True, text=True)
print(chk.stdout.strip(), chk.stderr.strip()[-800:])
assert chk.returncode == 0 and "imports OK" in chk.stdout
os.replace(tmp, PATH)
print("racemod.py patched")
