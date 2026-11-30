r"""patch_fastrays.py - add the `fastrays` extra to racemod.py (2026-11-15), ATOMICALLY: the panel imports racemod.py,
so the new text goes to a temp file, is compiled, then replaces the file in one step (os.replace).
Run once; refuses if already applied."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "racemod.py")
s = open(P, encoding="utf-8").read()
if "def _fastrays(" in s:
    sys.exit("already applied")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:90])
    s = s.replace(a, b)


rep('''set_racer_mode(_saved("racer_mode", RACER_MODE_DEFAULT))
''', '''set_racer_mode(_saved("racer_mode", RACER_MODE_DEFAULT))


# ---- fastrays: a ray visits only the objects near it (player 2026-11-15, modal: "Faster raycast"; replaces rayfast).
# The one ray entry castRay 0x00538400 (wheels + our AI rays) calls Bullet's btCollisionWorld::rayTest 0x0051e8f0 at
# 0x00538489; that loops over EVERY collision object (785..1144 live) - 24.9% of the main thread EXCLUSIVE even with
# `rayfast` caching the boxes (cpuprofile_20261114_222949). The door calls crdrive.dll cr_raytest(world, from, to,
# result, mask, step, mode, stats) instead (raygrid.rs + lib.rs): quiet objects (static flag +0xac bit 0, or asleep
# +0xb8 == 2) in a 16 m grid rebuilt once per physics step or when the list changes; a ray's candidates + every live
# object, in LIST ORDER, go to the ORIGINAL rayTest on a fake world (+8 count, +0x10 array). Same code, same order, fewer
# objects -> the same answer (the closest hit; ties to the first in list order). The step counter: the world's vtable
# slot internalSingleStepSimulation 0x005812b8 -> `inc [FR_GEN]; jmp 0x0053fb40` (its only caller is that slot).
# Mode 2 = CHECK: the original answers every ray, the fast path runs on a copy, differences + both costs are counted in
# FR_STATS (re-tools/fastrays_watch.py reads them, read-only). Mode 1 = On. Off = the extra off: no door at all.
# rayfast (2026-10-04) indexes its cache by an object's slot in the REAL list, so the two would fight: SUPERSEDES.
FR_CAVE = RC_CAVE + 0xB0                         # .. RC_END: after the smartracers door (161 bytes)
assert len(_smartracers(2)[1][2]) <= 0xB0 and len(_smartracers(1)[1][2]) <= 0xB0
FR_STATE = RC_FN + 4                             # zero tail: dword state (0 / 1 / -1), fn, step counter, pad
FR_FN = FR_STATE + 4
FR_GEN = FR_STATE + 8
FR_STATS = FR_STATE + 0x10                       # 16 dwords (crdrive lib.rs FRS_*)
assert FR_STATS + 64 <= HL_VA + HL_VSIZE
FR_CALL_SITE = 0x00538489                        # castRay: call 0x0051e8f0
FR_STEP_SLOT = 0x005812B8                        # btDiscreteDynamicsWorld vtable 0x0058125c + 0x5c
FR_MODE_RANGE = (1.0, 2.0)                       # 1 On, 2 Check (Off = the extra off)
FR_MODE_DEFAULT = 2.0                            # first in CHECK: prove it in the player's own city
FR_MODE = FR_MODE_DEFAULT
FR_MODE_NAMES = {1: "On", 2: "Check"}


def _fastrays(mode):
    strs = DT_DLL_NAME.encode() + b"\\0" + b"cr_raytest\\0"

    def door(at):
        return _s2asm(f"""
            cmp dword ptr [{FR_STATE:#x}], 0
            jne ready
            pushad
            mov dword ptr [{FR_STATE:#x}], -1
            call {DT_LOADER:#x}
            cmp dword ptr [{DT_LOADED:#x}], 1
            jne out
            push {at[1]:#x}
            call dword ptr [{IAT_LOADLIBRARYA:#x}]
            test eax, eax
            jz out
            push {at[2]:#x}
            push eax
            call dword ptr [{IAT_GETPROCADDRESS:#x}]
            test eax, eax
            jz out
            mov dword ptr [{FR_FN:#x}], eax
            mov dword ptr [{FR_STATE:#x}], 1
        out:
            popad
        ready:
            cmp dword ptr [{FR_STATE:#x}], 1
            jne orig
            push {FR_STATS:#x}
            push {int(mode)}
            push dword ptr [{FR_GEN:#x}]
            push dword ptr [esp+0x1c]
            push dword ptr [esp+0x1c]
            push dword ptr [esp+0x1c]
            push dword ptr [esp+0x1c]
            push ecx
            call dword ptr [{FR_FN:#x}]
            add esp, 32
            ret 0x10
        orig:
            jmp 0x0051e8f0
        """, FR_CAVE, RC_END)

    # two passes: the door's length decides where the step counter and the names go
    code = door((0, RC_CAVE, RC_CAVE))
    step_at = FR_CAVE + ((len(code) + 3) & ~3)
    step = _s2asm(f"""
            inc dword ptr [{FR_GEN:#x}]
            jmp 0x0053fb40
        """, step_at, RC_END)
    s_dll = step_at + ((len(step) + 3) & ~3)
    s_fn = s_dll + len(DT_DLL_NAME) + 1
    code = door((0, s_dll, s_fn))
    assert FR_CAVE + len(code) <= step_at
    assert s_dll + len(strs) <= RC_END, f"fastrays door + names: {s_dll + len(strs) - FR_CAVE} bytes"
    blob = code + bytes(step_at - FR_CAVE - len(code)) + step + bytes(s_dll - step_at - len(step)) + strs
    call_orig = b"\\xe8" + struct.pack("<i", 0x0051E8F0 - (FR_CALL_SITE + 5))
    call_new = b"\\xe8" + struct.pack("<i", FR_CAVE - (FR_CALL_SITE + 5))
    return [
        (FR_CALL_SITE, call_orig, call_new,
         f"fast rays ({FR_MODE_NAMES[int(mode)]}): castRay asks crdrive.dll cr_raytest instead of rayTest's every-object loop"),
        (FR_STEP_SLOT, struct.pack("<I", 0x0053FB40), struct.pack("<I", step_at),
         "fast rays: the physics step counts itself (internalSingleStepSimulation slot)"),
        (FR_CAVE, bytes(len(blob)), blob, f"fast rays door ({len(code)} + {len(step)} bytes) + crdrive.dll / cr_raytest"),
    ]


def set_fastrays_mode(m):
    """(Re)build PATCHES['fastrays'] for a mode: 1 On, 2 Check."""
    global FR_MODE
    if float(m) not in (1.0, 2.0):
        raise ValueError(f"fast rays mode {m}: 1 (On) or 2 (Check)")
    FR_MODE = float(m)
    PATCHES["fastrays"] = _fastrays(int(FR_MODE))


set_fastrays_mode(_saved("fastrays_mode", FR_MODE_DEFAULT))
''')
rep('''"smarttraffic", "smartracers", "waterlevel",''', '''"smarttraffic", "smartracers", "fastrays", "waterlevel",''')
rep('''"smartracers": ["drivetrain", "hlsect"],''', '''"smartracers": ["drivetrain", "hlsect"], "fastrays": ["drivetrain", "hlsect"],''')
rep('''SUPERSEDES = {"drivetrain": ["manual", "manpower"]}''', '''SUPERSEDES = {"drivetrain": ["manual", "manpower"], "fastrays": ["rayfast"]}''')
rep('''    "smartracers": ("racer_mode", lambda v: set_racer_mode(v), lambda: RACER_MODE, "mode", RACER_MODE_RANGE,
                    RACER_MODE_DEFAULT),''', '''    "smartracers": ("racer_mode", lambda v: set_racer_mode(v), lambda: RACER_MODE, "mode", RACER_MODE_RANGE,
                    RACER_MODE_DEFAULT),
    "fastrays": ("fastrays_mode", lambda v: set_fastrays_mode(v), lambda: FR_MODE, "mode", FR_MODE_RANGE,
                 FR_MODE_DEFAULT),''')

tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("racemod.py: fastrays added")
