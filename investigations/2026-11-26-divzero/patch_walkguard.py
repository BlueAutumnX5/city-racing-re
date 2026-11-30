r"""patch_walkguard.py - 2026-11-26: keeplinks gets a 2nd guard, the race walker's start cell (0x00432b92).
Atomic: backup once -> temp -> py_compile -> child test-import (asserts run) -> os.replace.
"""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
SRC = os.path.join(ROOT, "racemod.py")
BAK = os.path.join(ROOT, "investigations", "2026-11-26-divzero", "racemod_before_walkguard.py")
PY = sys.executable

s = open(SRC, encoding="utf-8").read()
assert "WG_CAVE" not in s, "already patched"
if not os.path.exists(BAK):
    shutil.copy2(SRC, BAK)

A1 = "assert HL_VA + 0x1D40C <= RS_CAVE and RS_K + 8 <= HL_VA + 0x1D600     # BA_T's end .. NO_CAVE (both defined further down)\n"
assert s.count(A1) == 1
NEW1 = A1 + r'''# 2026-11-26: the SAME divide-by-no-links sits in the race course walker 0x00432b40 (its only caller: race setup
# 0x00440570): start = the nearest yellow box within 10 cells of the billboard 0x0042c5d0(3, pos, 10), then
# `rand() % byte [box+0x20]` at 0x00432b92 - the walker's own loop already gives up on a box with no links
# (0x00432c45..), only its START box is unchecked. Proven in racesim (real walker, the player's World.pak, keeplinks
# + linkpath): 2 start spots by the lone box (560,163) -> EMU FAULT at the idiv 0x00432b97. Every other caller of
# 0x0042c5d0 (0x4316b0, 0x432760, 0x442c90, 0x44aba0, 0x44b7d0, 0x44c1f0) checks the count or reads only the
# position. 0x00432b92..0x00432b99 -> WG_CAVE: links -> as before (the same course, byte for byte); no links -> undo
# the walker's push ebx / push esi and leave through ITS OWN "no box" exit 0x00432b83 with eax = 0 (pop edi, pop ebp,
# add esp 0x44, ret 0x10) = no course from that billboard, the stock dead-end result.
WG_CAVE = RS_K + 0x10                            # +0x1D500 .. +0x1D540 (free and zero up to NO_CAVE +0x1D600)
_wg = _s2asm("""
        movzx ecx, byte ptr [edi+0x20]
        test ecx, ecx
        jz none
        cdq
        idiv ecx
        jmp 0x00432b99
    none:
        pop esi
        pop ebx
        xor eax, eax
        jmp 0x00432b83
""", WG_CAVE, WG_CAVE + 0x40)
assert WG_CAVE == HL_VA + 0x1D500 and WG_CAVE + 0x40 <= HL_VA + 0x1D600
'''
s = s.replace(A1, NEW1)

A2 = '''    (RS_NODE, bytes(24), bytes(16) + struct.pack("<2f", 4.0, 0.01), "reset guard: the stand-in box, 4 m, 1 cm"),
]
'''
assert s.count(A2) == 1
NEW2 = '''    (RS_NODE, bytes(24), bytes(16) + struct.pack("<2f", 4.0, 0.01), "reset guard: the stand-in box, 4 m, 1 cm"),
    (0x00432B92, bytes.fromhex("0fb64f2099f7f9"), _s2jmp(0x00432B92, WG_CAVE, 7),
     "race course start next to a traffic box with no links: no divide by zero, no course from that billboard"),
    (WG_CAVE, bytes(len(_wg)), _wg, f"race walk guard cave ({len(_wg)} bytes)"),
]
'''
s = s.replace(A2, NEW2)

tmp = SRC + ".walkguard.tmp.py"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
d = os.path.dirname(tmp)
r = subprocess.run([PY, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                    "sp=importlib.util.spec_from_file_location('rm_test',r'%s');m=importlib.util.module_from_spec(sp);"
                    "sp.loader.exec_module(m);"
                    "p=m.PATCHES['keeplinks'];print(len(p),'keeplinks entries');"
                    "print(hex(m.WG_CAVE),len(m._wg),'bytes',m._wg.hex(' '));"
                    "print([hex(v) for v,_,_,_ in p])" % (ROOT, tmp)],
                   capture_output=True, text=True, cwd=ROOT)
print(r.stdout, r.stderr[-3000:])
if r.returncode != 0:
    os.remove(tmp)
    raise SystemExit("child import FAILED - racemod.py untouched")
os.replace(tmp, SRC)
print("racemod.py patched; backup", BAK)
