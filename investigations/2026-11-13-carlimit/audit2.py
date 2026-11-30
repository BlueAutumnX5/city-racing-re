"""Car-limit audit step 2 (2026-11-13):
 a) every direct call of the 33 manager functions: is ecx the manager (mov ecx, 0x2649368 just before, or a call on
    `this` from inside another manager function)? Any address of them stored as data (vtables / pointers)?
 b) the manager / its list stored as a pointer anywhere in the file (data or code immediates other than mov ecx)
 c) indexed accesses [this + idx*s + disp] of ANY disp in the manager functions (parallel per-slot tables)"""
import sys, struct, capstone
from capstone.x86 import X86_OP_MEM, X86_OP_IMM, X86_OP_REG
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work/investigations/2026-11-13-carlimit")
import racemod
import importlib.util
spec = importlib.util.spec_from_file_location("a1", r"D:/Projects Overflow/City Racing Work/investigations/2026-11-13-carlimit/audit1.py")
import io, contextlib
buf = io.StringIO()
with contextlib.redirect_stdout(buf):
    a1 = importlib.util.module_from_spec(spec); spec.loader.exec_module(a1)
b, ro, TEXT, TEND, md, MGR = a1.b, a1.ro, a1.TEXT, a1.TEND, a1.md, a1.MGR
funcs = sorted(a1.done - {0x0054aa80})          # 0x0054aa80 = memset

print("a) direct callers of the manager functions")
code = b[ro:ro + a1.rs]
calls = {f: [] for f in funcs}
for k in range(len(code) - 5):
    if code[k] == 0xE8:
        t = TEXT + k + 5 + struct.unpack_from("<i", code, k + 1)[0]
        if t in calls:
            calls[t].append(TEXT + k)
bad = []
for f in funcs:
    for site in calls[f]:
        # look back up to 40 bytes for the last write to ecx
        ok = None
        for back in range(2, 48):
            seg = list(md.disasm(code[site - back - TEXT:site - TEXT + 5], site - back))
            if not seg or seg[-1].address != site:
                continue
            for i in seg[:-1]:
                if i.mnemonic in ("mov", "lea") and i.op_str.startswith("ecx,"):
                    ok = i
            if ok is not None:
                break
        caller_in = any(g <= site < g + 0x1800 for g in funcs)
        txt = f"{ok.mnemonic} {ok.op_str}" if ok else "?"
        if not (ok and ok.op_str == "ecx, 0x2649368"):
            bad.append((f, site, txt, caller_in))
print(f"   {sum(len(v) for v in calls.values())} call sites; not a plain `mov ecx, 0x2649368` before the call:")
for f, site, txt, inside in bad:
    print(f"   {f:08x} <- {site:08x}  last ecx write: {txt}  {'(inside a manager function)' if inside else ''}")
data_refs = []
for f in funcs:
    k = b.find(struct.pack("<I", f))
    while k >= 0:
        data_refs.append((f, k)); k = b.find(struct.pack("<I", f), k + 1)
print("   function addresses stored as dwords anywhere in the file:", [(hex(f), hex(k)) for f, k in data_refs] or "none")

print("b) the manager / list address as a dword anywhere (beyond the 47 mov ecx and the 7 absolute operands)")
for v in range(MGR, MGR + 0x130, 4):
    k = b.find(struct.pack("<I", v)); hits = []
    while k >= 0:
        hits.append(k); k = b.find(struct.pack("<I", v), k + 1)
    if hits:
        print(f"   {v:08x} (+{v - MGR:#x}): {len(hits)} at file offsets {[hex(h) for h in hits[:8]]}")

print("c) indexed accesses through `this` in the manager functions (any displacement)")
for f in funcs:
    this = {"ecx"}
    for i in a1.insns(f):
        for op in i.operands:
            if op.type == X86_OP_MEM and op.mem.base and op.mem.index and i.reg_name(op.mem.base) in this:
                print(f"   {f:08x}: {i.address:08x}  {i.mnemonic} {i.op_str}")
        if i.mnemonic == "call":
            this -= a1.CLOBBER; continue
        if i.mnemonic == "mov" and len(i.operands) == 2 and i.operands[0].type == X86_OP_REG:
            dst = i.reg_name(i.operands[0].reg); src = i.operands[1]
            if (src.type == X86_OP_REG and i.reg_name(src.reg) in this) or (src.type == X86_OP_IMM and src.imm == MGR):
                this.add(dst); continue
            this.discard(dst); continue
        for r in a1.writes(i):
            this.discard(r)
