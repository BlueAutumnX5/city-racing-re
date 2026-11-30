"""chaseaudit.py - static, READ-ONLY (2026-11-22, police chase racers): what the chase-state handler 0x0043cda0
(.. 0x0043d740) does with the PLAYER and with globals. Lists: every read of the player pointer [0x012D0C88], every
write to a global address (absolute [0x...] destination), and every call (with its target), so the "hand it a racer
as the player for one call" idea can be judged: it is safe only if the handler (and what it calls) READS the player
and writes nothing of the player's / the game's."""
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
from capstone import Cs, CS_ARCH_X86, CS_MODE_32  # noqa: E402

ex = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(ex)
b, v, r, rs = [s for s in secs if s[0] == 0x401000][0]
code = ex[r:r + rs]
md = Cs(CS_ARCH_X86, CS_MODE_32)
md.detail = False
lo, hi = int(sys.argv[1], 16), int(sys.argv[2], 16)
ins = list(md.disasm(code[lo - b:hi - b], lo))
reads, writes, calls = [], [], {}
for i in ins:
    s = f"{i.mnemonic} {i.op_str}"
    if "0x12d0c88" in i.op_str:
        reads.append((i.address, s))
    # a write to an absolute address: the first operand is [0x...] and the instruction writes its destination
    if i.mnemonic.startswith(("mov", "add", "sub", "inc", "dec", "fstp", "fst", "or", "and", "xor")) and \
            i.op_str.startswith(("dword ptr [0x", "byte ptr [0x", "word ptr [0x", "qword ptr [0x")):
        writes.append((i.address, s))
    if i.mnemonic == "call":
        calls.setdefault(i.op_str, []).append(i.address)
print(f"{lo:#x}..{hi:#x}: {len(ins)} instructions")
print(f"player pointer reads ({len(reads)}):")
for a, s in reads:
    print(f"   {a:#x}  {s}")
print(f"writes to globals ({len(writes)}):")
for a, s in writes:
    print(f"   {a:#x}  {s}")
print(f"calls ({len(calls)} targets):")
for t, at in sorted(calls.items(), key=lambda kv: kv[1][0]):
    print(f"   {t:14s} x{len(at)}  first at {at[0]:#x}")
