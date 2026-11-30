"""maptime.py - where drivesim2's time goes with the Stage 1 DLL: pe_image, mem_map, mem_write, and running one
export, for the old and new DLL (2026-11-22)."""
import sys
import time

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_PROT_ALL  # noqa: E402
import drivesim2  # noqa: E402

for p in sys.argv[1:]:
    t0 = time.perf_counter()
    base, img, exports = drivesim2.pe_image(p)
    t1 = time.perf_counter()
    mu = Uc(UC_ARCH_X86, UC_MODE_32)
    mu.mem_map(base, (len(img) + 0xFFF) & ~0xFFF, UC_PROT_ALL)
    t2 = time.perf_counter()
    mu.mem_write(base, bytes(img))
    t3 = time.perf_counter()
    nz = sum(1 for o in range(0, len(img), 0x10000) if img[o:o + 0x10000].count(0) != len(img[o:o + 0x10000]))
    print(f"{p[-45:]}: image {len(img) / 1e6:.2f} MB ({nz} non-zero 64K blocks); pe_image {1e3 * (t1 - t0):.1f} ms, "
          f"mem_map {1e3 * (t2 - t1):.1f} ms, mem_write {1e3 * (t3 - t2):.1f} ms")
