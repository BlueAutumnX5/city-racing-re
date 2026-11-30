r"""trafspreadcheck.py - racemod `trafspread` (2026-11-13: new traffic anywhere 60 m .. spawn distance, even per area)
executed in Unicorn from the spawner's real read site 0x00442e84 to 0x00442e8c (+ the stock store to [esp+0xc]).
Checks, at spawn 280 and at 140: every distance within 60..spawn; the share inside 170 m / the median match an even
spread over the area; the attempts differ (no stuck generator); eax / ecx / edx / xmm0 / esp as the spawner left them;
the police ring constant untouched; spawn 60 = 60."""
import os, struct, sys, math
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod, racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_ESP, UC_X86_REG_XMM0,
                               UC_X86_REG_XMM1)
STK = 0x07900000
OK = []
def check(label, ok):
    OK.append(bool(ok)); print(f"  {'OK ' if ok else 'BAD'} {label}")
def draws(spawn, n):
    racemod.set_traffic(spawn=spawn, despawn=max(racemod.TRAFFIC_DESPAWN, spawn + 20))
    s = racesim.Sim(["modsect", "hlsect", "slack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein", "view",
                     "trafspread"])
    mu = s.mu
    mu.mem_map(STK, 0x10000, UC_PROT_ALL)
    out, kept = [], True
    for k in range(n):
        mu.reg_write(UC_X86_REG_ESP, STK + 0x8000)
        mu.reg_write(UC_X86_REG_EAX, 0x11111111); mu.reg_write(UC_X86_REG_ECX, 0x22222222)
        mu.reg_write(UC_X86_REG_EDX, 0x33333333); mu.reg_write(UC_X86_REG_XMM0, 0)
        mu.emu_start(0x00442E84, 0x00442E8C, count=60)
        d = struct.unpack("<f", struct.pack("<I", mu.reg_read(UC_X86_REG_XMM1) & 0xFFFFFFFF))[0]
        out.append(d)
        kept &= (mu.reg_read(UC_X86_REG_EAX), mu.reg_read(UC_X86_REG_ECX), mu.reg_read(UC_X86_REG_EDX),
                 mu.reg_read(UC_X86_REG_ESP), mu.reg_read(UC_X86_REG_XMM0)) == \
            (0x11111111, 0x22222222, 0x33333333, STK + 0x8000, 0)
    police = struct.unpack("<f", mu.mem_read(0x00569A54, 4))[0]
    return out, kept, police
def main():
    for S in (280.0, 140.0):
        d, kept, police = draws(S, 20000)
        lo = min(60.0, S)
        inside = sum(x < (lo + S) / 2 for x in d) / len(d)
        want = (((lo + S) / 2) ** 2 - lo * lo) / (S * S - lo * lo)
        med = sorted(d)[len(d) // 2]
        want_med = math.sqrt(lo * lo + 0.5 * (S * S - lo * lo))
        print(f"spawn {S:g}: min {min(d):.1f}, max {max(d):.1f}, inside {(lo + S) / 2:g} m {inside:.3f} "
              f"(even area {want:.3f}), median {med:.1f} (want {want_med:.1f}), distinct {len(set(d))}")
        check(f"spawn {S:g}: all within {lo:g}..{S:g} m", min(d) >= lo - 1e-3 and max(d) <= S + 1e-3)
        check(f"spawn {S:g}: spread evenly per area (share + median within 1.5 %)",
              abs(inside - want) < 0.015 and abs(med - want_med) < 0.015 * want_med)
        check(f"spawn {S:g}: every attempt its own spot ({len(set(d))} distinct of {len(d)})", len(set(d)) > 0.9 * len(d))
        check(f"spawn {S:g}: eax / ecx / edx / xmm0 / esp kept for the spawner", kept)
        check(f"spawn {S:g}: police ring untouched ({police:g})", police == 140.0)
    d, _, _ = draws(60.0, 200)
    check(f"spawn 60 (the slider's least): always 60 ({min(d):.2f}..{max(d):.2f})",
          abs(min(d) - 60) < 1e-3 and abs(max(d) - 60) < 1e-3)
    print(); print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)
if __name__ == "__main__":
    sys.exit(0 if main() else 1)
