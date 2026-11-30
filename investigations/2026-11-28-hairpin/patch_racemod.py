r"""patch_racemod.py - 2026-11-28 list item #9: racemod extra `hairpins` (AI follows hairpins) + `known_extras` in the
saved state (the panel ticks a default-on extra the installed state never knew). Atomic: backup once -> temp ->
py_compile -> child test-import (builds PATCHES['hairpins'], asserts) -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-hairpin")
SRC = os.path.join(ROOT, "racemod.py")

BLOCK = r'''

# ---- hairpins: AI follows hairpins (list item #9, player 2026-11-28: "Traffics and AI racers was taking a shortcut
# when on hairpin turns ... fix that without making them worse at the roads"; modal: racers "steer near, brake early",
# traffic "new routes continue from the old one", its own panel box, on). Measured first: investigations\
# 2026-11-28-hairpin\README.txt. Logic in crdrive hairpin.rs (+ its old-vs-new sim on the player's roads).
#  RACERS: the brain (state 3, 0x0043ea60) sets throttle / pedal from its local aim direction (+0x7f4c x .. +0x7f54
#  z) and then steers by the same direction. Door at 0x0043f181 (`comiss xmm0, xmm4; movss xmm3, [0x569018]`, the
#  steering block's start): cr_hp_racer(car) may rewrite the direction toward a nearer place on the route (only where
#  the line to the brain's aim would cut more than 2.5 m inside) and the speed (the stricter of the brain's, the near
#  aim's and a braking plan for the tight bends ahead); then xmm4 = the new z, the two instructions, on at 0x0043f18c.
#  TRAFFIC: the brain (state 2, 0x0043c660) renews its 20-point route only at count - 2 <= target, replacing it.
#  Door at 0x0043c762 (`lea eax, [ecx-2]; cmp [esi+0x7f48], eax; jb 0x0043c8ef`, ecx = count >= 2):
#  cr_hp_traffic(car) may append the next route 8 points before the end (the game's own builder 0x00432760, the
#  stock start and far point), then the stock test runs on the (new) count.
#  Both: xmm0-7 kept around the call (the brains keep values in them), pushad / popad, the DLL found once by the
#  shared loader (HP_STATE 0 untried / 1 ok / -1 failed: no DLL or an older one without the exports -> shipped code).
HP_CAVE = HL_VA + 0x1B840                        # .. HP_END: free .crhl gap after kerbs' cave (KB_CAVE .. +0x1B840)
HP_END = HL_VA + 0x1C000                         # BLINK_DOOR
assert KB_CAVE + 0x40 <= HP_CAVE and HP_END <= BLINK_DOOR
HP_STATE = HL_VA + 0x159000                      # zero tail, after racerchase's block: state, cr_hp_racer, cr_hp_traffic
HP_RFN = HP_STATE + 4
HP_TFN = HP_STATE + 8
assert HP_STATE >= HL_VA + 0x158014 and HP_TFN + 4 <= HL_VA + HL_VSIZE   # past racerchase PC_STATE..PC_HEAT (defined below; tailcheck.py checks)
HP_NAMES = ("cr_hp_racer", "cr_hp_traffic")


def _hp_call(fn):
    """call fn(esi) with every general register and xmm0-7 kept"""
    save = "".join(f"    movups xmmword ptr [esp+{16 * i:#x}], xmm{i}\n" for i in range(8))
    load = "".join(f"    movups xmm{i}, xmmword ptr [esp+{16 * i:#x}]\n" for i in range(8))
    return ("    sub esp, 0x80\n" + save + "    pushad\n    push esi\n"
            f"    call dword ptr [{fn:#x}]\n    add esp, 4\n    popad\n" + load + "    add esp, 0x80\n")


def _hp_build(s_dll):
    s_r = s_dll + len(DT_DLL_NAME) + 1
    s_t = s_r + len(HP_NAMES[0]) + 1
    loader = _s2asm(f"""
    cmp dword ptr [{HP_STATE:#x}], 0
    jne l_done
    pushad
    mov dword ptr [{HP_STATE:#x}], -1
    call {DT_LOADER:#x}
    cmp dword ptr [{DT_LOADED:#x}], 1
    jne l_out
    push {s_dll:#x}
    call dword ptr [{IAT_LOADLIBRARYA:#x}]
    test eax, eax
    jz l_out
    mov ebx, eax
    push {s_r:#x}
    push ebx
    call dword ptr [{IAT_GETPROCADDRESS:#x}]
    test eax, eax
    jz l_out
    mov dword ptr [{HP_RFN:#x}], eax
    push {s_t:#x}
    push ebx
    call dword ptr [{IAT_GETPROCADDRESS:#x}]
    test eax, eax
    jz l_out
    mov dword ptr [{HP_TFN:#x}], eax
    mov dword ptr [{HP_STATE:#x}], 1
l_out:
    popad
l_done:
    ret
""", HP_CAVE, HP_END)
    r_at = HP_CAVE + len(loader)
    racer = _s2asm(f"""
    call {HP_CAVE:#x}
    cmp dword ptr [{HP_STATE:#x}], 1
    jne r_stock
{_hp_call(HP_RFN)}
    movss xmm4, dword ptr [esi+0x7f54]
r_stock:
    comiss xmm0, xmm4
    movss xmm3, dword ptr [0x569018]
    jmp 0x0043f18c
""", r_at, HP_END)
    t_at = r_at + len(racer)
    traffic = _s2asm(f"""
    call {HP_CAVE:#x}
    cmp dword ptr [{HP_STATE:#x}], 1
    jne t_stock
{_hp_call(HP_TFN)}
    mov ecx, dword ptr [esi+0x7f44]
t_stock:
    lea eax, [ecx-2]
    cmp dword ptr [esi+0x7f48], eax
    jb 0x0043c8ef
    jmp 0x0043c771
""", t_at, HP_END)
    return loader + racer + traffic, r_at, t_at


def _hairpins():
    nul = bytes(1)
    strs = DT_DLL_NAME.encode() + nul + HP_NAMES[0].encode() + nul + HP_NAMES[1].encode() + nul
    code, _, _ = _hp_build(HP_CAVE + 0x300)
    s_dll = HP_CAVE + ((len(code) + 3) & ~3)
    code, racer_at, traffic_at = _hp_build(s_dll)
    assert s_dll + len(strs) <= HP_END, f"hairpins doors + names: {s_dll + len(strs) - HP_CAVE} bytes"
    blob = code + bytes(s_dll - HP_CAVE - len(code)) + strs
    return [
        (0x0043F181, bytes.fromhex("0f2fc4f30f101d18905600"), _s2jmp(0x0043F181, racer_at, 11),
         "hairpins: racers steer + brake through crdrive.dll cr_hp_racer before steering"),
        (0x0043C762, bytes.fromhex("8d41fe3986487f00000f827e010000"), _s2jmp(0x0043C762, traffic_at, 15),
         "hairpins: traffic appends its next route early (crdrive.dll cr_hp_traffic)"),
        (HP_CAVE, bytes(len(blob)), blob, f"hairpins loader + doors ({len(code)} bytes) + crdrive.dll / names"),
    ]


def hp_doors():
    """(racer door, traffic door): the two door addresses in HP_CAVE (each starts with `call loader`)"""
    return tuple(va + 5 + struct.unpack("<i", new[1:5])[0] for va, _, new, _ in PATCHES["hairpins"][:2])


PATCHES["hairpins"] = _hairpins()
'''

ANCHOR = '\nPATCHES["smarttraffic"] = _smarttraffic()\n'


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "hairpins" not in s, "racemod.py already patched"
    bak = os.path.join(INV, "racemod_before_hairpins.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    subs = [
        (ANCHOR, ANCHOR + BLOCK),
        ('"smarttraffic", "smartracers", "racerchase",', '"smarttraffic", "smartracers", "hairpins", "racerchase",'),
        ('"smartracers": ["drivetrain", "hlsect"], ',
         '"smartracers": ["drivetrain", "hlsect"], "hairpins": ["drivetrain", "hlsect"], '),
        ('            s["carsounds"] = dict(CARSOUNDS)\n            if remember is not None:',
         '            s["carsounds"] = dict(CARSOUNDS)\n'
         '            s["known_extras"] = list(EXTRAS)   # the panel ticks a default-on extra this list never had (11-28)\n'
         '            if remember is not None:'),
    ]
    for old, new in subs:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".hairpins.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)   # text mode: CRLF like the file
    py_compile.compile(tmp, doraise=True)
    probe = ("p=m.PATCHES['hairpins'];print('patches',[hex(x[0]) for x in p],'cave bytes',len(p[2][2]));"
             "print('doors',[hex(d) for d in m.hp_doors()]);"
             "print('in EXTRAS', 'hairpins' in m.EXTRAS, 'requires', m.REQUIRES['hairpins']);"
             "print('HP_STATE', hex(m.HP_STATE))")
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-2500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - racemod.py untouched")
    os.replace(tmp, SRC)
    print("racemod.py patched; backup", bak)


if __name__ == "__main__":
    main()
