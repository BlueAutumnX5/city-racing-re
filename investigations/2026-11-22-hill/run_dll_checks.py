"""run_dll_checks.py - every root check that loads crdrive.dll, one after another, against the DLL in target/
(2026-11-22 hill fix, 66A6A3A6). Prints each check's exit code, time and last lines; full logs next to this file."""
import os
import subprocess
import sys
import time

ROOT = r"D:\Projects Overflow\City Racing Work"
HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = ["airwheelcheck.py", "hudsim.py", "gearsim.py", "smartracerscheck.py", "smarttrafficcheck.py",
          "trafficdllcheck.py", "fastrayscheck.py", "echocheck.py", "watercheck.py", "blinkcheck.py"]
bad = 0
for c in CHECKS:
    t0 = time.time()
    p = subprocess.run([sys.executable, c], cwd=ROOT, capture_output=True, text=True, timeout=1800)
    out = (p.stdout or "") + (p.stderr or "")
    open(os.path.join(HERE, "after_" + c.replace(".py", ".txt")), "w").write(out)
    tail = [ln for ln in out.strip().splitlines() if ln.strip()][-2:]
    fails = sum(1 for ln in out.splitlines() if ln.lstrip().startswith("FAIL"))
    bad += p.returncode != 0 or fails > 0
    print(f"{c:22s} exit {p.returncode}  FAIL lines {fails}  {time.time() - t0:5.0f} s  | " + " / ".join(tail), flush=True)
print("ALL OK" if not bad else f"{bad} check(s) need a look")
