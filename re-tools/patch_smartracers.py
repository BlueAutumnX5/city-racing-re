r"""patch_smartracers.py - add the `smartracers` extra to racemod.py (2026-11-14 evening), ATOMICALLY: the panel imports
racemod.py, so the new text goes to a temp file, is compiled, then replaces the file in one step (os.replace).
Run once; refuses if already applied."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "racemod.py")
s = open(P, encoding="utf-8").read()
if "def _smartracers(" in s:
    sys.exit("already applied")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:90])
    s = s.replace(a, b)


rep('''PATCHES["smarttraffic"] = _smarttraffic()
''', '''PATCHES["smarttraffic"] = _smarttraffic()


# ---- smartracers: racers that look ahead (player 2026-11-14 evening: "now for racers. Can we make it aware, too? But I
# need radio buttons too for this because these shipped blind racers usually what makes this game a chaos"; modals:
# Blind / Reckless / Aware, aware racers avoid traffic, police and each other but still fight the player; police later
# with the same buttons). The shipped racer brain (state 3, 0x0043ea60) swerves at the last moment around the first box
# on its line (0x00434170 at 0x0043eeed + an aim offset of one car width), never brakes, never looks ahead in time. At
# 0x0043f217 `cmp dword ptr [esi+0x7f98], ebp` (it has written throttle / pedal / steering; the stuck timer follows)
# RACERS ([esi+0xc8c] == 1) call crdrive.dll cr_racer(car, list, count, mode) (racer.rs: prediction, overtaking lines,
# rays + remembered poles; Reckless never lifts off, Aware also brakes; the player is never avoided), which may rewrite
# the controls; then the compare is redone (ebp = 0 and xmm0 = 0, as the code after it expects). Blind = the extra off:
# no door, the shipped code untouched. Mode = racer_mode: 1 Reckless, 2 Aware. Proofs: investigations\\2026-11-14-traffic.
RC_CAVE = HL_DDS + 0x100080                      # .. RC_END: after the reflector cookie (1,048,704 bytes)
RC_END = HL_VA + HL_RSIZE - 0x10                 # the section's end marker
RC_STATE = HL_VA + 0x153410                      # zero tail, after smarttraffic's: dword state (0 / 1 / -1), fn
RC_FN = RC_STATE + 4
assert RC_STATE >= ST_FN + 4 and RC_FN + 4 <= HL_VA + HL_VSIZE
RACER_MODE_RANGE = (1.0, 2.0)                    # 1 Reckless, 2 Aware (Blind = the extra off)
RACER_MODE_DEFAULT = 2.0
RACER_MODE = RACER_MODE_DEFAULT
RACER_MODE_NAMES = {1: "Reckless", 2: "Aware"}


def _smartracers(mode):
    strs = DT_DLL_NAME.encode() + b"\\0" + b"cr_racer\\0"

    def build(s_dll):
        s_fn = s_dll + len(DT_DLL_NAME) + 1
        return _s2asm(f"""
            cmp dword ptr [esi+0xc8c], 1
            jne done
            cmp dword ptr [{RC_STATE:#x}], 0
            jne ready
            pushad
            mov dword ptr [{RC_STATE:#x}], -1
            call {DT_LOADER:#x}
            cmp dword ptr [{DT_LOADED:#x}], 1
            jne out
            push {s_dll:#x}
            call dword ptr [{IAT_LOADLIBRARYA:#x}]
            test eax, eax
            jz out
            push {s_fn:#x}
            push eax
            call dword ptr [{IAT_GETPROCADDRESS:#x}]
            test eax, eax
            jz out
            mov dword ptr [{RC_FN:#x}], eax
            mov dword ptr [{RC_STATE:#x}], 1
        out:
            popad
        ready:
            cmp dword ptr [{RC_STATE:#x}], 1
            jne done
            pushad
            push {int(mode)}
            push dword ptr [{TRAFFIC_MGR + 0x128:#x}]
            push {TRAFFIC_MGR + 0x28:#x}
            push esi
            call dword ptr [{RC_FN:#x}]
            add esp, 16
            popad
            xorps xmm0, xmm0
        done:
            cmp dword ptr [esi+0x7f98], ebp
            jmp 0x0043f21d
        """, RC_CAVE, RC_END)
    code = build(RC_CAVE + 0x100)
    s_dll = RC_CAVE + ((len(code) + 3) & ~3)
    code = build(s_dll)
    assert s_dll + len(strs) <= RC_END, f"smartracers door + names: {s_dll + len(strs) - RC_CAVE} bytes"
    blob = code + bytes(s_dll - RC_CAVE - len(code)) + strs
    return [
        (0x0043F217, bytes.fromhex("39ae987f0000"), _s2jmp(0x0043F217, RC_CAVE, 6),
         f"smart racers ({RACER_MODE_NAMES[int(mode)]}): racers hand their controls to crdrive.dll cr_racer"),
        (RC_CAVE, bytes(len(blob)), blob, f"smart racers door ({len(code)} bytes) + crdrive.dll / cr_racer"),
    ]


def set_racer_mode(m):
    """(Re)build PATCHES['smartracers'] for a racer mode: 1 Reckless, 2 Aware."""
    global RACER_MODE
    if float(m) not in (1.0, 2.0):
        raise ValueError(f"racer mode {m}: 1 (Reckless) or 2 (Aware)")
    RACER_MODE = float(m)
    PATCHES["smartracers"] = _smartracers(int(RACER_MODE))


set_racer_mode(_saved("racer_mode", RACER_MODE_DEFAULT))
''')
rep('''"smarttraffic", "waterlevel",''', '''"smarttraffic", "smartracers", "waterlevel",''')
rep('''"smarttraffic": ["drivetrain", "hlsect"],''', '''"smarttraffic": ["drivetrain", "hlsect"], "smartracers": ["drivetrain", "hlsect"],''')
rep('''    "carlimit": ("car_limit", lambda v: set_carlimit(v), lambda: CL_N, "cars", CL_N_RANGE, CL_N_DEFAULT),''',
    '''    "carlimit": ("car_limit", lambda v: set_carlimit(v), lambda: CL_N, "cars", CL_N_RANGE, CL_N_DEFAULT),
    "smartracers": ("racer_mode", lambda v: set_racer_mode(v), lambda: RACER_MODE, "mode", RACER_MODE_RANGE,
                    RACER_MODE_DEFAULT),''')

tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("racemod.py: smartracers added")
