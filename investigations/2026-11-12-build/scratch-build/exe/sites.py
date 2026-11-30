"""Bytes at every planned hook site (factory baseline) + any branch that lands INSIDE a patched range."""
import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\re-tools")
from pdis import rd
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

SITES = [(0x43091E, 4), (0x42BC21, 4), (0x42BC5D, 4), (0x42BCA2, 4), (0x42BD02, 7),
         (0x42D4BF, 22), (0x42D758, 5), (0x42D850, 11), (0x42D8F5, 15), (0x42D9E3, 15), (0x4296E2, 11)]
for a, n in SITES:
    print(f"{a:#x} {rd(a, n).hex()}")

md = Cs(CS_ARCH_X86, CS_MODE_32)
FUNCS = [(0x429470, 0x4297f0), (0x42b9c0, 0x42bd20), (0x42d260, 0x42d850), (0x42d850, 0x42db00), (0x430850, 0x430c00)]
targets = {}
for lo, hi in FUNCS:
    for i in md.disasm(rd(lo, hi - lo), lo):
        if i.mnemonic.startswith("j") or i.mnemonic == "call":
            try:
                t = int(i.op_str, 16)
            except ValueError:
                continue
            targets.setdefault(t, []).append(i.address)
# whole .text: rel32 jmp/jcc/call into the ranges
text = rd(0x401000, 0x166000)
for k in range(len(text) - 6):
    b = text[k]
    if b in (0xE8, 0xE9):
        t = 0x401000 + k + 5 + struct.unpack_from("<i", text, k + 1)[0]
        targets.setdefault(t, []).append(0x401000 + k)
    elif b == 0x0F and 0x80 <= text[k + 1] <= 0x8F:
        t = 0x401000 + k + 6 + struct.unpack_from("<i", text, k + 2)[0]
        targets.setdefault(t, []).append(0x401000 + k)
for a, n in SITES:
    inside = {t: s for t, s in targets.items() if a < t < a + n}
    start = targets.get(a, [])
    print(f"{a:#x}+{n}: branches to start {[hex(x) for x in start][:6]}, INSIDE {[(hex(t), [hex(x) for x in s][:4]) for t, s in inside.items()]}")
