r"""patch_fastrays_wheel.py - the fastrays door also hands over castRay's caller (2026-11-16: live objects in a grid for
WHEEL rays, crdrive lib.rs VEH_CAST_RET), and the counters grow to 32 dwords. ATOMIC (temp, compile, os.replace).
Run once; refuses if already applied."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "racemod.py")
s = open(P, encoding="utf-8").read()
if "castRay's own caller" in s:
    sys.exit("already applied")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:90])
    s = s.replace(a, b)


rep('''FR_STATS = FR_STATE + 0x10                       # 16 dwords (crdrive lib.rs FRS_*)
assert FR_STATS + 64 <= HL_VA + HL_VSIZE''', '''FR_STATS = FR_STATE + 0x10                       # 32 dwords (crdrive lib.rs FRS_*)
assert FR_STATS + 128 <= HL_VA + HL_VSIZE''')
rep('''            push {FR_STATS:#x}
            push {int(mode)}
            push dword ptr [{FR_GEN:#x}]
            push dword ptr [esp+0x1c]
            push dword ptr [esp+0x1c]
            push dword ptr [esp+0x1c]
            push dword ptr [esp+0x1c]
            push ecx
            call dword ptr [{FR_FN:#x}]
            add esp, 32
            ret 0x10''', '''            push dword ptr [esp+0x70]
            push {FR_STATS:#x}
            push {int(mode)}
            push dword ptr [{FR_GEN:#x}]
            push dword ptr [esp+0x20]
            push dword ptr [esp+0x20]
            push dword ptr [esp+0x20]
            push dword ptr [esp+0x20]
            push ecx
            call dword ptr [{FR_FN:#x}]
            add esp, 36
            ret 0x10''')
rep('''# rayfast (2026-10-04) indexes its cache by an object's slot in the REAL list, so the two would fight: SUPERSEDES.''',
    '''# rayfast (2026-10-04) indexes its cache by an object's slot in the REAL list, so the two would fight: SUPERSEDES.
# 2026-11-16: the door also passes castRay's own caller - [esp+0x70] at the door (castRay's prologue: 3 pushes, sub
# 0x4c, push edi, 4 args, the call = 0x70) - so WHEEL rays (btRaycastVehicle::rayCast returns to 0x00538afa; they run
# only inside a step, after integrate) can take the live objects (cars) from a grid too.''')
tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("racemod.py: fastrays door passes castRay's caller")
