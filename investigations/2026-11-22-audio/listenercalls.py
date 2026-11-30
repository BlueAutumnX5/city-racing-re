"""listenercalls.py - READ-ONLY static scan: every COM call through the 3D listener (CAudioManager +4) in game.exe -
a `mov reg, [x + 4]` of the manager followed within a few instructions by `call [vt + N]` - with the method name
(IDirectSound3DListener vtable) and the pushed arguments. 2026-11-22: does the game set the listener's VELOCITY
(Doppler), its rolloff / doppler / distance factors?"""
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
from capstone import Cs, CS_ARCH_X86, CS_MODE_32  # noqa: E402

NAMES = {0x28: "SetAllParameters", 0x2c: "SetDistanceFactor", 0x30: "SetDopplerFactor", 0x34: "SetOrientation",
         0x38: "SetPosition", 0x3c: "SetRolloffFactor", 0x40: "SetVelocity", 0x44: "CommitDeferredSettings"}
ex = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(ex)
b, v, r, rs = [s for s in secs if s[0] == 0x401000][0]
code = ex[r:r + rs]
md = Cs(CS_ARCH_X86, CS_MODE_32)
md.skipdata = True  # capstone otherwise STOPS at the first undecodable byte (data in .text)
ins = list(md.disasm(code, b))
print(f"{len(ins):,} instructions, last at {ins[-1].address:#x}; the known commit 0x46e6f9 decoded: "
      f"{any(i.address == 0x46e6f9 for i in ins)}")
REGS = ("eax", "ebx", "ecx", "edx", "esi", "edi", "ebp")
for k, i in enumerate(ins):
    if i.mnemonic != "call":
        continue
    off = None
    if i.op_str.startswith("dword ptr [") and "+ " in i.op_str:
        try:
            off = int(i.op_str.split("+ ")[1].rstrip("]"), 16)
        except ValueError:
            continue
    elif i.op_str in REGS:
        # the game's style: mov edx, dword ptr [ecx + 0x44] ... call edx
        for w in reversed(ins[max(0, k - 6):k]):
            if w.mnemonic == "mov" and w.op_str.startswith(i.op_str + ", dword ptr [") and "+ " in w.op_str:
                try:
                    off = int(w.op_str.split("+ ")[1].rstrip("]"), 16)
                except ValueError:
                    pass
                break
    if off not in NAMES:
        continue
    window = ins[max(0, k - 14):k]
    # the listener: some `[reg + 4]` load of the manager (0x26b70b8) or the absolute 0x26b70bc in the window
    if not any(("+ 4]" in w.op_str and w.mnemonic == "mov") or "0x26b70bc" in w.op_str for w in window):
        continue
    if not any("0x26b70b8" in w.op_str or "0x26b70bc" in w.op_str for w in ins[max(0, k - 60):k]) and \
            not (0x46b000 <= i.address < 0x470000):
        continue
    print(f"{i.address:#x}  {NAMES[off]}")
    for w in window[-8:]:
        print(f"      {w.address:#x}  {w.mnemonic} {w.op_str}")
