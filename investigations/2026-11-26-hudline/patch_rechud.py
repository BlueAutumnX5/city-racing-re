r"""patch_rechud.py - 2026-11-26: the debug recorder's ON-SCREEN line (player's modal: "Last event line",
"Top-left, under stats"). racemod: drivetrain resolves a 9th export cr_overlay (its spare slot DT_BASE+0x24), new extra
`rechud` (REC_HUD +132 = 1, the overlay's end 0x00402e5d -> RH_CAVE). Atomic: backup once -> temp -> py_compile ->
child test-import -> os.replace.
"""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
SRC = os.path.join(ROOT, "racemod.py")
BAK = os.path.join(ROOT, "investigations", "2026-11-26-hudline", "racemod_before_rechud.py")
s = open(SRC, encoding="utf-8").read()
assert "rechud" not in s, "already patched"
if not os.path.exists(BAK):
    shutil.copy2(SRC, BAK)


def sub(old, new):
    global s
    assert s.count(old) == 1, old[:80]
    s = s.replace(old, new)


# 1. the 9th export
sub('''DT_LOADED, DT_FN = DT_BASE, DT_BASE + 4          # dword state (0 untried, 1 ok, -1 failed), 8 fn pointers
DT_FUNCS = ["cr_car_init", "cr_drive", "cr_sound", "cr_key", "cr_hud_text", "cr_tach", "cr_tach_color",
            "cr_version"]
DT_F = {n: DT_FN + 4 * i for i, n in enumerate(DT_FUNCS)}
''', '''DT_LOADED, DT_FN = DT_BASE, DT_BASE + 4          # dword state (0 untried, 1 ok, -1 failed), 9 fn pointers
DT_FUNCS = ["cr_car_init", "cr_drive", "cr_sound", "cr_key", "cr_hud_text", "cr_tach", "cr_tach_color",
            "cr_version", "cr_overlay"]                 # cr_overlay (11-26, rechud): the spare slot DT_BASE+0x24
DT_F = {n: DT_FN + 4 * i for i, n in enumerate(DT_FUNCS)}
''')
sub('''DT_TCOL, DT_TANG = DT_BASE + 0x28, DT_BASE + 0x2C
''', '''DT_TCOL, DT_TANG = DT_BASE + 0x28, DT_BASE + 0x2C
assert DT_FN + 4 * len(DT_FUNCS) <= DT_TCOL, "the export table must end before the tach colour"
''')

# 2. the rechud extra, after overlay + hudkey (OV_SHOW) and the walk guard (WG_CAVE)
sub('''PATCHES["overlay"] = _overlay()
PATCHES["hudkey"] = _hudkey()
''', '''PATCHES["overlay"] = _overlay()
PATCHES["hudkey"] = _hudkey()


# ---- rechud: the debug recorder's ON-SCREEN line (player's modal 2026-11-26: "Last event line", "Top-left, under
# stats"). The developer overlay 0x00402630 (thiscall, edi = the HUD from 0x00402653 on) ends at 0x00402e5d
# `mov ecx, [esp+0x13c]` (its security cookie): every path joins there, drawn or skipped. A jmp to RH_CAVE: the overlay
# drew (OV_SHOW 1 - G hides it - and the stock 2nd gate [0x012d0c98] 0) and crdrive.dll has cr_overlay ->
# cr_overlay(edi) (cdecl): crdrive recorder::glue::overlay draws the recorder's last event with the overlay's own font
# 0x00470260 (scale 0.525, yellow) one line under its 17 / 20 lines; then the original instruction, back to
# 0x00402e64. eax / ecx / edx are free there (the epilogue reloads ecx), the x87 stack is empty (each overlay line pops
# its st0). +132 = 1 tells crdrive the line is wanted; it shows only while the recorder records.
RH_CAVE = WG_CAVE + 0x40                         # +0x1D540 .. +0x1D580 (free and zero up to NO_CAVE +0x1D600)
_rh = _s2asm(f"""
        cmp dword ptr [{OV_SHOW:#x}], 1
        jne done
        cmp dword ptr [0x012d0c98], 0
        jne done
        cmp dword ptr [{DT_LOADED:#x}], 1
        jne done
        mov eax, dword ptr [{DT_F['cr_overlay']:#x}]
        test eax, eax
        jz done
        push edi
        call eax
        add esp, 4
    done:
        mov ecx, dword ptr [esp+0x13c]
        jmp 0x00402e64
""", RH_CAVE, RH_CAVE + 0x40)
assert RH_CAVE == HL_VA + 0x1D540 and RH_CAVE + 0x40 <= NO_CAVE
PATCHES["rechud"] = [
    (REC_HUD, struct.pack("<I", 0), struct.pack("<I", 1),
     "debug recorder: the last event on screen, under the top-left stats (crdrive reads settings +132)"),
    (0x00402E5D, bytes.fromhex("8b8c243c010000"), _s2jmp(0x00402E5D, RH_CAVE, 7),
     "debug recorder on-screen line: the developer overlay's end calls cr_overlay while the overlay shows"),
    (RH_CAVE, bytes(len(_rh)), _rh, f"recorder on-screen line cave ({len(_rh)} bytes)"),
]
''')

# 3. the lists: EXTRAS (after recorder), REQUIRES
sub('"plantseed", "recorder")', '"plantseed", "recorder", "rechud")')
sub('"recorder": ["drivetrain"],', '"recorder": ["drivetrain"], "rechud": ["recorder", "overlay", "hlsect"],')

tmp = SRC + ".rechud.tmp.py"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                    "sp=importlib.util.spec_from_file_location('rm_test',r'%s');m=importlib.util.module_from_spec(sp);"
                    "sp.loader.exec_module(m);"
                    "print('DT_F cr_overlay', hex(m.DT_F['cr_overlay']), 'DT_BASE+0x24', hex(m.DT_BASE+0x24));"
                    "print('rechud', [(hex(v), len(n)) for v,o,n,w in m.PATCHES['rechud']]);"
                    "print('cave', m._rh.hex(' '));"
                    "print('in EXTRAS', 'rechud' in m.EXTRAS, m.EXTRAS.index('rechud') > m.EXTRAS.index('recorder'));"
                    "print('REQUIRES', m.REQUIRES['rechud'])" % (ROOT, tmp)],
                   capture_output=True, text=True, cwd=ROOT)
print(r.stdout, r.stderr[-3000:])
if r.returncode != 0:
    os.remove(tmp)
    raise SystemExit("child import FAILED - racemod.py untouched")
os.replace(tmp, SRC)
print("racemod.py patched; backup", BAK)
