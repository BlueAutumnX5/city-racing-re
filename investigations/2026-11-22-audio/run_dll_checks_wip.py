"""run_dll_checks_wip.py [dll] - every root check that loads crdrive.dll, against the WIP build (default: Stage 1's
target-wip), each in its own process through with_dll.py. hudsim.py is left out: stale since before 2026-11-22 (it
crashes the same way with the installed DLL; task chip offered)."""
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
DLL = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, r"target-wip\i686-pc-windows-msvc\release\crdrive.dll")
CHECKS = ["drivesim2.py", "airwheelcheck.py", "gearsim.py", "smartracerscheck.py", "smarttrafficcheck.py",
          "trafficdllcheck.py", "fastrayscheck.py", "echocheck.py", "watercheck.py", "blinkcheck.py", "policecheck.py",
          "recordercheck.py"]
print("DLL:", DLL)
bad = 0
for c in CHECKS:
    t0 = time.time()
    p = subprocess.run([sys.executable, os.path.join(HERE, "with_dll.py"), DLL, c], capture_output=True, text=True,
                       timeout=1800)
    out = (p.stdout or "") + (p.stderr or "")
    open(os.path.join(HERE, "stage1_" + c.replace(".py", ".txt")), "w").write(out)
    tail = [ln for ln in out.strip().splitlines() if ln.strip()][-1:]
    fails = sum(1 for ln in out.splitlines() if ln.lstrip().startswith("FAIL"))
    loaded = DLL.lower() in out.lower() or "crdrive.dll" not in out.lower()
    bad += p.returncode != 0 or fails > 0
    print(f"{c:22s} exit {p.returncode}  FAIL lines {fails}  {time.time() - t0:5.0f} s  | " + " / ".join(tail), flush=True)
print("ALL OK" if not bad else f"{bad} check(s) need a look")
