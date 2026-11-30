"""setter_sites.py - every call of the AI state setter 0x004363d0 in the pristine exe (racemod.BACKUP), with the state
it pushes (the last `push imm` in the 16 bytes before the call). Question: who sets a car to 3 (racing)? If only the
race start does, an 'out' racer that becomes 3 again = a NEW race (maybe a new car at the same address)."""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
from capstone import Cs, CS_ARCH_X86, CS_MODE_32  # noqa: E402

buf = open(racemod.BACKUP, "rb").read()
TEXT_LO, TEXT_HI = 0x00401000, 0x00560000
raw0 = racemod.va2raw(buf, TEXT_LO)
md = Cs(CS_ARCH_X86, CS_MODE_32)
SETTER = 0x004363D0
for va in range(TEXT_LO, TEXT_HI - 5):
    r = raw0 + va - TEXT_LO
    if buf[r] != 0xE8 or va + 5 + struct.unpack_from("<i", buf, r + 1)[0] != SETTER:
        continue
    pre = buf[r - 16:r]
    state = "?"
    for k in range(16):          # decode from each start; keep a run that ends exactly at the call
        ins = list(md.disasm(pre[k:], va - 16 + k))
        if ins and ins[-1].address + ins[-1].size == va:
            pushes = [i for i in ins if i.mnemonic == "push"]
            if pushes:
                state = pushes[-1].op_str
            break
    print(f"{va:#010x}  push {state}")
