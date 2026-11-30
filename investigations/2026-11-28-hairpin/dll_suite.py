r"""dll_suite.py <crdrive.dll> - every root check that loads crdrive.dll, against the given DLL (with_dll.py points
racemod.DT_DLL_SRC at it; the Apply path is never touched). Prints one line each and ALL OK / N FAILED."""
import os
import re
import subprocess
import sys
import time

ROOT = r"D:\Projects Overflow\City Racing Work"
WITH = os.path.join(ROOT, "investigations", "2026-11-22-audio", "with_dll.py")
CHECKS = ["drivesim2.py", "airwheelcheck.py", "gearsim.py", "smartracerscheck.py", "smarttrafficcheck.py",
          "trafficdllcheck.py", "fastrayscheck.py", "echocheck.py", "watercheck.py", "blinkcheck.py", "policecheck.py",
          "recordercheck.py", "hairpindllcheck.py", "sirentestcheck.py"]


def main():
    dll = sys.argv[1]
    print("DLL:", dll)
    bad = 0
    for c in CHECKS:
        t = time.time()
        p = subprocess.run([sys.executable, WITH, dll, c], capture_output=True, text=True, cwd=ROOT, timeout=1800)
        out = p.stdout + p.stderr
        fails = len([ln for ln in out.splitlines() if re.search(r"\b(BAD|FAIL)\b", ln)])
        last = [ln for ln in out.splitlines() if ln.strip()][-1:] or [""]
        ok = p.returncode == 0 and fails == 0
        bad += not ok
        print(f"{c:22} exit {p.returncode}  FAIL lines {fails:<4} {time.time() - t:4.0f} s  | {last[0][:90]}", flush=True)
    print("ALL OK" if not bad else f"{bad} FAILED")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())
