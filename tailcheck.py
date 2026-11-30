r"""tailcheck.py - the .crhl section's ZERO TAIL (HL_VA + 0x121000 .. HL_VA + HL_VSIZE) is shared by several extras'
runtime data; none may overlap (2026-11-22: racerchase's state block sat inside the drive log TD_TABLE, which smart
racers / traffic write at runtime, so the police doors never ran). Checks:
  1. the declared regions (racemod's own constants and sizes) do not overlap and fit the section
  2. every racemod global address in the tail lies inside a declared region (a new allocation must be declared here)
  3. every fixed tail address in crdrive's Rust source (0x0271_1000 + 0x..) lies inside a declared region
    tailcheck.py      exit 0 = all passed"""
import glob
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import racemod as R  # noqa: E402

OK = []


def check(label, cond, extra=""):
    OK.append(bool(cond))
    print(("  OK  " if cond else "  BAD ") + label + (f"  {extra}" if extra else ""))


TAIL_LO, TAIL_HI = R.HL_VA + 0x121000, R.HL_VA + R.HL_VSIZE
CL_MAX = int(R.CL_N_RANGE[1])
REGIONS = [  # (name, start, bytes)
    ("linger dust pool LG_POOL", R.LG_POOL, R.LG_N * 0x60),
    ("linger visible list LG_VIS", R.LG_VIS, 4 * R.LG_N),
    ("carlimit list CL_LIST (max)", R.CL_LIST, 4 * CL_MAX),
    ("smarttraffic ST_STATE/FN", R.ST_STATE, 8),
    ("smartracers RC_STATE/FN", R.RC_STATE, 8),
    ("fastrays FR_STATE..FR_STATS", R.FR_STATE, R.FR_STATS + 128 - R.FR_STATE),
    ("drive log TD_TABLE", R.TD_TABLE, R.TD_SLOTS * R.TD_ENTRY),
    ("racerchase PC_STATE..PC_HEAT", R.PC_STATE, R.PC_HEAT + 4 - R.PC_STATE),
    ("hairpins HP_STATE/RFN/TFN", R.HP_STATE, R.HP_TFN + 4 - R.HP_STATE),
    ("sirens SR_STATE/FN", R.SR_STATE, R.SR_FN + 4 - R.SR_STATE),
]
REGIONS.sort(key=lambda r: r[1])
print(f".crhl zero tail {TAIL_LO:#x} .. {TAIL_HI:#x}")
for name, a, n in REGIONS:
    print(f"  +{a - R.HL_VA:#08x} .. +{a + n - R.HL_VA:#08x}  {n:7d} bytes  {name}")
    check(f"{name} inside the tail", TAIL_LO <= a and a + n <= TAIL_HI)
for (n1, a1, s1), (n2, a2, s2) in zip(REGIONS, REGIONS[1:]):
    check(f"{n1} ends before {n2}", a1 + s1 <= a2, f"{a1 + s1:#x} vs {a2:#x}")


def inside(addr):
    return next((n for n, a, s in REGIONS if a <= addr < a + s), None)


strays = []
for k, v in vars(R).items():
    if k.isupper() and isinstance(v, int) and not isinstance(v, bool) and TAIL_LO <= v < TAIL_HI and not inside(v):
        strays.append(f"{k}={v:#x}")
check("every racemod tail address is inside a declared region", not strays, strays)

rs = []
for path in glob.glob(os.path.join(HERE, "rust", "crdrive", "src", "*.rs")):
    for m in re.finditer(r"0x0271_1000\s*\+\s*0x([0-9A-Fa-f_]+)", open(path, encoding="utf-8").read()):
        va = 0x02711000 + int(m.group(1).replace("_", ""), 16)
        if TAIL_LO <= va < TAIL_HI:
            where = inside(va)
            rs.append((os.path.basename(path), va, where))
bad = [f"{f} {va:#x}" for f, va, w in rs if not w]
check(f"crdrive's fixed tail addresses ({len(rs)}) are inside declared regions", not bad,
      bad or sorted({f"{f}: {w}" for f, _, w in rs}))
check("racemod PC_HEAT == crdrive police.rs PC_HEAT",
      any(f == "police.rs" and va == R.PC_HEAT for f, va, _ in rs))
print(f"{sum(OK)}/{len(OK)} checks passed")
sys.exit(0 if all(OK) else 1)
