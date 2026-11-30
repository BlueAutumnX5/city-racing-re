r"""hairpincheck.py - racemod `hairpins` (AI follows hairpins, list item #9, 2026-11-28): the two doors on the REAL exe
bytes in Unicorn, old (no hairpins) vs now. Stand-ins for crdrive's cr_hp_racer / cr_hp_traffic count their calls, keep
their argument, write the fields the real ones may write and clobber eax / ecx / edx and EVERY xmm register (the brains
keep values in xmm registers across the door).
  racer door 0x0043f181 (the steering block's start):
  - old: `comiss xmm0, xmm4; movss xmm3, [0x569018]` then on at 0x0043f18c
  - now, DLL there: called once with the car; xmm4 = the new +0x7f54, xmm0-2 / xmm5-7 as before, xmm3 = the stock
    constant, flags = comiss(xmm0, new z), general registers + esp as before, on at 0x0043f18c
  - no DLL / an older one (state -1): exactly the old exit (registers, xmm, flags)
  traffic door 0x0043c762 (the stock "route used up?" test, ecx = count):
  - old: count - 2 <= target -> 0x0043c771 (the stock renewal), else 0x0043c8ef
  - now: the stand-in appends (count 20 -> 30): no stock renewal (0x0043c8ef); appends nothing: the stock renewal
    with ecx = 20; xmm3 (the renewal's 100 m factor) and every register kept
  - no DLL: exactly the old branches
  loader: resolves both exports once (state 1); the DLL failing / an export missing -> state -1, never called"""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
import tallcheck  # noqa: E402
from unicorn import UC_HOOK_CODE  # noqa: E402
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX,  # noqa: E402
                               UC_X86_REG_EDI, UC_X86_REG_EDX, UC_X86_REG_EFLAGS, UC_X86_REG_EIP, UC_X86_REG_ESI,
                               UC_X86_REG_ESP, UC_X86_REG_XMM0)

H = tallcheck.HEAP
CAR = H + 0x200000
STUB_R, STUB_T, STUB_NONE = H + 0x300000, H + 0x300100, H + 0x300200
CNT, ARG = H + 0x301000, H + 0x301004
LL_STUB, GPA_STUB = H + 0x302000, H + 0x302010
GEN = (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_ESI, UC_X86_REG_EDI,
       UC_X86_REG_EBP, UC_X86_REG_ESP)
XMM = [UC_X86_REG_XMM0 + i for i in range(8)]
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def image(with_hp):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "drivetrain") + (("hairpins",) if with_hp else ()):
        for va, orig, new, why in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def asm(src):
    from keystone import Ks, KS_ARCH_X86, KS_MODE_32
    return bytes(Ks(KS_ARCH_X86, KS_MODE_32).asm(src, 0)[0])


# clobber eax / ecx / edx and xmm0-7 (each xmm a different junk pattern), as any cdecl function may
CLOBBER = ("mov eax, 0x13579bdf; movd xmm0, eax; "
           + "".join(f"pshufd xmm{i}, xmm0, {i * 37 % 256}; paddd xmm{i}, xmm{i}; " for i in range(1, 8))
           + "pshufd xmm0, xmm0, 0x1b; mov eax, 0xdeadbeef; mov ecx, 0xdeadbeef; mov edx, 0xdeadbeef; ")


def stub_racer():
    # count, keep the arg, [arg+0x7f54] = 0.25, [arg+0x7f4c] = 0.6, clobber, ret
    z, x = (struct.unpack("<I", struct.pack("<f", v))[0] for v in (0.25, 0.6))
    return asm(f"inc dword ptr [{CNT:#x}]; mov eax, [esp+4]; mov [{ARG:#x}], eax; "
               f"mov dword ptr [eax+0x7f54], {z:#x}; mov dword ptr [eax+0x7f4c], {x:#x}; " + CLOBBER + "ret")


def stub_traffic():
    # count, keep the arg, [arg+0x7f44] = 30 (an append), clobber, ret
    return asm(f"inc dword ptr [{CNT:#x}]; mov eax, [esp+4]; mov [{ARG:#x}], eax; "
               "mov dword ptr [eax+0x7f44], 30; " + CLOBBER + "ret")


def stub_none():
    return asm(f"inc dword ptr [{CNT:#x}]; " + CLOBBER + "ret")


def emu(exe):
    E = tallcheck.Emu(exe)
    E.mu.mem_write(STUB_R, stub_racer())
    E.mu.mem_write(STUB_T, stub_traffic())
    E.mu.mem_write(STUB_NONE, stub_none())
    return E


def setup(E, state, rfn=STUB_R, tfn=STUB_T):
    mu = E.mu
    mu.mem_write(racemod.HP_STATE, struct.pack("<iII", state, rfn, tfn))
    mu.mem_write(CNT, bytes(8))
    mu.mem_write(CAR, bytes(0x8200))
    sp = H + 0x100000 - 0x400
    mu.mem_write(sp, bytes(0x300))
    regs = {UC_X86_REG_EAX: 0xA0A0A0A0, UC_X86_REG_EBX: 0xB0B0B0B0, UC_X86_REG_EDX: 0xD0D0D0D0,
            UC_X86_REG_ESI: CAR, UC_X86_REG_EDI: CAR + 0x7F4C, UC_X86_REG_EBP: 0, UC_X86_REG_ESP: sp}
    for r, v in regs.items():
        mu.reg_write(r, v)
    xmm = [int.from_bytes(bytes([0x11 * (i + 1)]) * 16, "little") for i in range(8)]
    xmm[0] = 0                                         # the brains have xmm0 = 0 at both doors
    for r, v in zip(XMM, xmm):
        mu.reg_write(r, v)
    return regs, xmm


def snap(mu):
    return ({r: mu.reg_read(r) for r in GEN}, [mu.reg_read(r) for r in XMM],
            mu.reg_read(UC_X86_REG_EFLAGS) & 0x8D5, mu.reg_read(UC_X86_REG_EIP))


def u32(mu, a):
    return struct.unpack("<I", mu.mem_read(a, 4))[0]


def run_racer(E, state, z=-0.75, rfn=STUB_R):
    mu = E.mu
    regs, xmm = setup(E, state, rfn=rfn)
    mu.mem_write(CAR + 0x7F54, struct.pack("<f", z))
    xmm[4] = struct.unpack("<I", struct.pack("<f", z))[0]
    mu.reg_write(XMM[4], xmm[4])
    mu.reg_write(UC_X86_REG_ECX, 0xC0C0C0C0)
    mu.emu_start(0x0043F181, 0x0043F18C, count=400)
    return snap(mu), u32(mu, CNT), u32(mu, ARG)


def run_traffic(E, state, cnt, tgt, tfn=STUB_T):
    mu = E.mu
    regs, xmm = setup(E, state, tfn=tfn)
    mu.mem_write(CAR + 0x7F44, struct.pack("<II", cnt, tgt))
    mu.reg_write(UC_X86_REG_ECX, cnt)
    mu.reg_write(UC_X86_REG_EDI, CAR + 0x7F44)
    stops = (0x0043C771, 0x0043C8EF)

    def hook(uc, a, s, _):
        if a in stops:
            uc.emu_stop()
    h = mu.hook_add(UC_HOOK_CODE, hook)
    mu.emu_start(0x0043C762, 0, count=400)
    mu.hook_del(h)
    return snap(mu), u32(mu, CNT), u32(mu, ARG)


def main():
    old, new = emu(image(False)), emu(image(True))
    rd, td = racemod.hp_doors()
    print(f"hairpins: racer door 0x0043f181 -> {rd:#x}, traffic door 0x0043c762 -> {td:#x}, state {racemod.HP_STATE:#x}")
    o = bytes(old.mu.mem_read(0x0043F181, 11)) + bytes(old.mu.mem_read(0x0043C762, 15))
    n = bytes(new.mu.mem_read(0x0043F181, 11)) + bytes(new.mu.mem_read(0x0043C762, 15))
    check(f"old: the factory bytes; now jmps to the doors {n[:5].hex()} / {n[11:16].hex()}",
          o == bytes.fromhex("0f2fc4f30f101d18905600" "8d41fe3986487f00000f827e010000") and n[0] == 0xE9 and n[11] == 0xE9)

    # ---- racer door
    (g_o, x_o, f_o, e_o), c, _ = run_racer(old, 0)
    (g_n, x_n, f_n, e_n), c, a = run_racer(new, 1)
    const3 = struct.unpack("<I", bytes(new.mu.mem_read(0x00569018, 4)))[0]
    z_bits = struct.unpack("<I", struct.pack("<f", 0.25))[0]
    exp = list(x_o)
    exp[4] = z_bits
    xm = all(x_n[i] == exp[i] for i in (0, 1, 2, 4, 5, 6, 7)) and (x_n[3] & 0xFFFFFFFF) == const3
    # comiss(0, 0.25): 0 < 0.25 -> CF 1, ZF 0, PF 0; old comiss(0, -0.75): CF 0
    check(f"racer, DLL there: called {c}x with the car {a:#x}; xmm4 = the new z, the other xmm kept, xmm3 = the "
          f"stock constant; flags {f_n:#x} (CF set: 0 < 0.25); registers + esp kept; on at {e_n:#x}",
          c == 1 and a == CAR and xm and (f_n & 1) == 1 and (f_n & 0x40) == 0 and g_n == g_o and e_n == 0x0043F18C)
    check(f"racer, old exit: flags {f_o:#x} (CF clear: 0 > -0.75), xmm3 = the constant, on at {e_o:#x}",
          (f_o & 1) == 0 and (x_o[3] & 0xFFFFFFFF) == const3 and e_o == 0x0043F18C)
    s_n, c, _ = run_racer(new, -1)
    check(f"racer, no DLL (state -1): never called ({c}), exactly the old exit (registers, xmm, flags, eip)",
          c == 0 and s_n == (g_o, x_o, f_o, e_o))
    (g_r, x_r, f_r, e_r), c, _ = run_racer(new, 1, rfn=STUB_NONE)
    check(f"racer, the DLL changes nothing: called {c}x, then the old exit",
          c == 1 and (g_r, x_r, f_r, e_r) == (g_o, x_o, f_o, e_o))

    # ---- traffic door
    rows = []
    for cnt, tgt in ((20, 10), (20, 18), (20, 19)):
        (go, xo, fo, eo), _, _ = run_traffic(old, 0, cnt, tgt)
        (gs, xs, fs, es), c0, _ = run_traffic(new, -1, cnt, tgt)
        (ga, xa, fa, ea), c1, a1 = run_traffic(new, 1, cnt, tgt)
        (gz, xz, fz, ez), c2, _ = run_traffic(new, 1, cnt, tgt, tfn=STUB_NONE)
        want_old = 0x0043C771 if cnt - 2 <= tgt else 0x0043C8EF
        # appended: ecx = the new count 30 and eax = 30 - 2 from the stock test (and its flags); the rest kept
        keep = lambda g: {k: v for k, v in g.items() if k not in (UC_X86_REG_ECX, UC_X86_REG_EAX)}
        ok = (eo == want_old and (gs, xs, fs, es) == (go, xo, fo, eo) and c0 == 0
              and c1 == 1 and a1 == CAR and ea == 0x0043C8EF and xa == xo and keep(ga) == keep(go)
              and ga[UC_X86_REG_ECX] == 30 and ga[UC_X86_REG_EAX] == 28
              and c2 == 1 and ez == eo and xz == xo and gz == go)
        rows.append((f"count {cnt} target {tgt}: old -> {eo:#x}, appended -> {ea:#x}, nothing appended -> {ez:#x}", ok))
    for label, ok in rows:
        check("traffic, " + label + " (no DLL = old; registers + every xmm kept)", ok)

    # ---- the loader
    mu = new.mu
    names = []

    def ll(uc, a, s, _):
        sp = uc.reg_read(UC_X86_REG_ESP)
        uc.reg_write(UC_X86_REG_EAX, 0x6E000000)
        uc.reg_write(UC_X86_REG_ESP, sp + 8)
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(sp, 4))[0])

    missing = []

    def gpa(uc, a, s, _):
        sp = uc.reg_read(UC_X86_REG_ESP)
        p = struct.unpack("<I", uc.mem_read(sp + 8, 4))[0]
        name = bytes(uc.mem_read(p, 32)).split(b"\0")[0].decode()
        names.append(name)
        uc.reg_write(UC_X86_REG_EAX, 0 if name in missing else {"cr_hp_racer": STUB_R, "cr_hp_traffic": STUB_T}[name])
        uc.reg_write(UC_X86_REG_ESP, sp + 12)
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(sp, 4))[0])
    mu.mem_write(LL_STUB, b"\xcc")
    mu.mem_write(GPA_STUB, b"\xcc")
    mu.hook_add(UC_HOOK_CODE, ll, begin=LL_STUB, end=LL_STUB)
    mu.hook_add(UC_HOOK_CODE, gpa, begin=GPA_STUB, end=GPA_STUB)
    iat = (bytes(mu.mem_read(racemod.IAT_LOADLIBRARYA, 4)), bytes(mu.mem_read(racemod.IAT_GETPROCADDRESS, 4)))
    mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL_STUB))
    mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA_STUB))
    dt_loader = bytes(mu.mem_read(racemod.DT_LOADER, 1))
    mu.mem_write(racemod.DT_LOADER, b"\xc3")           # drivetrain's own loader: already done (DT_LOADED preset)

    def loader_run(dt_loaded, miss):
        missing[:] = miss
        names.clear()
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dt_loaded))
        s_c = run_racer(new, 0)[1]
        st = struct.unpack("<iII", mu.mem_read(racemod.HP_STATE, 12))
        mu.mem_write(CNT, bytes(4))
        return st, s_c, list(names)
    st, c, nm = loader_run(1, [])
    # run_racer(new, 0) writes state 0 then the door loads: the stand-ins were resolved, then called once
    check(f"loader: DLL there -> state {st[0]}, cr_hp_racer {st[1]:#x}, cr_hp_traffic {st[2]:#x} (asked {nm}), "
          f"called {c}x", st == (1, STUB_R, STUB_T) and nm == ["cr_hp_racer", "cr_hp_traffic"] and c == 1)
    st, c, nm = loader_run(-1, [])
    check(f"loader: drivetrain's DLL failed -> state {st[0]}, never asked {nm}, never called ({c})",
          st[0] == -1 and nm == [] and c == 0)
    st, c, nm = loader_run(1, ["cr_hp_traffic"])
    check(f"loader: an older crdrive.dll without cr_hp_traffic -> state {st[0]}, never called ({c})",
          st[0] == -1 and c == 0)
    mu.mem_write(racemod.DT_LOADER, dt_loader)
    mu.mem_write(racemod.IAT_LOADLIBRARYA, iat[0])
    mu.mem_write(racemod.IAT_GETPROCADDRESS, iat[1])
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
