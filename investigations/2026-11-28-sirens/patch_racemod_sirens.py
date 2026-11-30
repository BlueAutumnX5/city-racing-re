r"""patch_racemod_sirens.py - 2026-11-28 evening, audio Stage 3a: racemod extra `sirens` (each police car its own
siren, following it - the player's modal 2026-11-22). The chase brain's PlayHorn call at 0x0043d5c0 -> a cave that
asks crdrive.dll cr_siren(car) (sirens.rs) and answers 0; no DLL / export -> the game's own PlayHorn. SETTINGS +80 = 1
tells the DLL. Atomic: backup once -> temp -> py_compile -> child test-import -> os.replace. CRLF kept."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-sirens")
SRC = os.path.join(ROOT, "racemod.py")

BLOCK = r'''

# ---- sirens: each police car its OWN siren, following it (audio Stage 3; the player's modal 2026-11-22: "sirens = EACH
# POLICE CAR ITS OWN, following it (Hrn10/11, random pitch per loop as original)"; built 2026-11-28, crdrive sirens.rs).
# The chase brain (state 4) asks for the siren every frame while the car holds no horn handle: 0x0043d5b2
# `cmp [esi+0x7ff8], ebx; jne 0x0043d5ce; push esi; mov ecx, 0x026b70b8; call 0x0046d3f0` (PlayHorn, thiscall, ret 4:
# ONE shared siren voice, placed once, only within 50 m) `; xorps xmm1, xmm1; mov [esi+0x7ff8], eax`.
# Door: that call -> SR_CAVE: crdrive.dll cr_siren(car) (remember the car; the DLL plays, follows and fades every
# chasing car's own Hrn10 / Hrn11 voices from the echoes' frame door) and answer 0 (no handle: the brain asks again
# next frame). No DLL / no export -> the game's own PlayHorn (the shipped siren). eax = 0 for the caller; every other
# general register and xmm0-7 kept; the stack exactly as PlayHorn leaves it (ret 4). SETTINGS +80 = 1: the DLL's switch.
SR_CAVE = HL_VA + 0x1BC00                        # .. SR_END: the unused end of hairpins' gap (its doors + names end +0x1B9EA)
SR_END = HL_VA + 0x1C000                         # BLINK_DOOR
SR_STATE = HL_VA + 0x159010                      # zero tail after hairpins' HP_STATE..HP_TFN: state (0 / 1 / -1), fn
SR_FN = SR_STATE + 4
assert SR_STATE >= HP_TFN + 4 and SR_FN + 4 <= HL_VA + HL_VSIZE
SR_NAME = "cr_siren"


def _sr_build(s_dll):
    s_fn = s_dll + len(DT_DLL_NAME) + 1
    save = "".join(f"    movups xmmword ptr [esp+{16 * i:#x}], xmm{i}\n" for i in range(8))
    load = "".join(f"    movups xmm{i}, xmmword ptr [esp+{16 * i:#x}]\n" for i in range(8))
    return _s2asm(f"""
    cmp dword ptr [{SR_STATE:#x}], 0
    jne s_known
    pushad
    mov dword ptr [{SR_STATE:#x}], -1
    call {DT_LOADER:#x}
    cmp dword ptr [{DT_LOADED:#x}], 1
    jne s_out
    push {s_dll:#x}
    call dword ptr [{IAT_LOADLIBRARYA:#x}]
    test eax, eax
    jz s_out
    push {s_fn:#x}
    push eax
    call dword ptr [{IAT_GETPROCADDRESS:#x}]
    test eax, eax
    jz s_out
    mov dword ptr [{SR_FN:#x}], eax
    mov dword ptr [{SR_STATE:#x}], 1
s_out:
    popad
s_known:
    cmp dword ptr [{SR_STATE:#x}], 1
    jne s_stock
    sub esp, 0x80
{save}    pushad
    push dword ptr [esp+0xa4]
    call dword ptr [{SR_FN:#x}]
    add esp, 4
    popad
{load}    add esp, 0x80
    xor eax, eax
    ret 4
s_stock:
    jmp 0x0046d3f0
""", SR_CAVE, SR_END)


def _sirens():
    nul = bytes(1)
    strs = DT_DLL_NAME.encode() + nul + SR_NAME.encode() + nul
    code = _sr_build(SR_CAVE + 0x200)
    s_dll = SR_CAVE + ((len(code) + 3) & ~3)
    code = _sr_build(s_dll)
    assert s_dll + len(strs) <= SR_END, f"sirens door + names: {s_dll + len(strs) - SR_CAVE} bytes"
    hp = [p for p in PATCHES["hairpins"] if p[0] == HP_CAVE][0]
    assert HP_CAVE + len(hp[2]) <= SR_CAVE, "hairpins' doors grew into the sirens cave"
    blob = code + bytes(s_dll - SR_CAVE - len(code)) + strs
    return [
        (0x0043D5C0, bytes.fromhex("e82bfe0200"), b"\xe8" + struct.pack("<i", SR_CAVE - (0x0043D5C0 + 5)),
         "sirens: the chase brain's siren request -> crdrive.dll cr_siren (each police car its own siren)"),
        (SR_CAVE, bytes(len(blob)), blob, f"sirens door ({len(code)} bytes) + crdrive.dll / cr_siren"),
        (DT_SETTINGS + 80, bytes(4), struct.pack("<I", 1), "sirens: on (crdrive.dll reads SETTINGS +80)"),
    ]


PATCHES["sirens"] = _sirens()
'''

SUBS = [
    ('PATCHES["hairpins"] = _hairpins()\n', 'PATCHES["hairpins"] = _hairpins()\n' + BLOCK.lstrip("\n").join(["\n", ""])),
    ('"hydrolock", "echoes", "keeplinks"', '"hydrolock", "echoes", "sirens", "keeplinks"'),
    ('"hydrolock": ["water"], ', '"hydrolock": ["water"], "sirens": ["echoes", "drivetrain", "hlsect"], '),
]

PROBE = r"""
p = m.PATCHES['sirens']
print('patches', len(p), [hex(x[0]) for x in p])
print('in EXTRAS', 'sirens' in m.EXTRAS, m.EXTRAS.index('sirens') == m.EXTRAS.index('echoes') + 1)
print('requires', m.REQUIRES['sirens'])
door = p[0][2]
print('door target ok', door[0] == 0xE8 and 0x0043D5C5 + int.from_bytes(door[1:5], 'little', signed=True) == m.SR_CAVE)
print('cave bytes', len(p[1][2]))
"""


def main():
    raw = open(SRC, "rb").read()
    crlf = b"\r\n" in raw
    s = raw.decode("utf-8").replace("\r\n", "\n")
    assert 'PATCHES["sirens"]' not in s, "already patched"
    bak = os.path.join(INV, "racemod_before_sirens.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".sirens.tmp.py"
    open(tmp, "wb").write((s.replace("\n", "\r\n") if crlf else s).encode("utf-8"))
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);exec(%r)" % (ROOT, tmp, PROBE)], capture_output=True, text=True,
                       cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-2500:])
    if r.returncode != 0 or "door target ok True" not in r.stdout or "in EXTRAS True True" not in r.stdout:
        os.remove(tmp)
        raise SystemExit("child test FAILED - racemod.py untouched")
    os.replace(tmp, SRC)
    print("racemod.py patched; backup", bak)


if __name__ == "__main__":
    main()
