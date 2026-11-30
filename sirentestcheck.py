r"""sirentestcheck.py - the per-car police sirens (racemod `sirens`, crdrive sirens.rs, audio Stage 3, 2026-11-28) on the
REAL 32-bit crdrive.dll and REAL DirectSound: runs rust\sirentest (built if missing) against racemod.DT_DLL_SRC (the
Apply path; investigations\2026-11-22-audio\with_dll.py points it at another DLL). Inaudible: the sirens play ~1 km
from DirectSound's listener. Exit 0 = all its checks passed."""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import racemod  # noqa: E402

CRATE = os.path.join(HERE, "rust", "sirentest")
EXE = os.path.join(CRATE, "target", "i686-pc-windows-msvc", "release", "sirentest.exe")


def main():
    if not os.path.exists(EXE):
        r = subprocess.run(["cargo", "build", "--release", "--target", "i686-pc-windows-msvc"], cwd=CRATE,
                           capture_output=True, text=True)
        if r.returncode != 0:
            print(r.stdout[-2000:], r.stderr[-2000:])
            print("BAD sirentest did not build")
            return 1
    dll = racemod.DT_DLL_SRC
    print("crdrive.dll:", dll)
    r = subprocess.run([EXE, dll], capture_output=True, text=True, timeout=120)
    out = (r.stdout + r.stderr).rstrip()
    print(out.replace("  FAIL  ", "  BAD "))
    lines = out.splitlines()
    ok = sum(1 for ln in lines if ln.startswith("  OK  "))
    bad = sum(1 for ln in lines if ln.startswith("  FAIL  ")) or (1 if r.returncode != 0 else 0)
    print(f"{ok}/{ok + bad} checks passed")   # checkall reads N/M (sirentest stops at its first failure)
    return 0 if r.returncode == 0 and bad == 0 and ok > 0 else 1


if __name__ == "__main__":
    sys.exit(main())
