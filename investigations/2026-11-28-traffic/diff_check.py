r"""diff_check.py - which bytes of the dispatcher differ in the installed exe, and which record bytes 0x004363d0(6) writes
that realtime.state_writes does not (read only)."""
import os
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
try:
    import realtimecheck as rc  # noqa: E402  (runs its checks on import; we only reuse its loader)
except SystemExit:
    rc = sys.modules['realtimecheck']
from capstone import CS_ARCH_X86, CS_MODE_32, Cs  # noqa: E402

a = rc.file_bytes(rc.fac, 0x0043FA90, 0x5A)
b = rc.file_bytes(rc.ins, 0x0043FA90, 0x5A)
md = Cs(CS_ARCH_X86, CS_MODE_32)
print("factory:")
for i in md.disasm(a, 0x0043FA90):
    print(f"  {i.address:#x} {i.mnemonic} {i.op_str}")
print("installed:")
for i in md.disasm(b, 0x0043FA90):
    print(f"  {i.address:#x} {i.mnemonic} {i.op_str}")

import random  # noqa: E402
rng = random.Random(5)
rec = bytearray(rng.getrandbits(8) for _ in range(0x9000))
struct.pack_into("<I", rec, rc.realtime.STATE, rc.realtime.DRIVING)
rc.mu.mem_write(rc.CAR, bytes(rec))
rc.call(0x004363D0, [6])
game = rc.mu.mem_read(rc.CAR, 0x9000)
diff = [o for o in range(0x9000) if game[o] != rec[o]]
print("bytes 0x004363d0(6) changed:", sorted({o & ~3 for o in diff}) and [hex(o) for o in sorted({o & ~3 for o in diff})])

