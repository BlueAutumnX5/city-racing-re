"""hudsim_with.py <dll> - run hudsim.py with a chosen crdrive.dll (A/B: is a hudsim failure the new DLL's or older?)"""
import runpy
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402

racemod.DT_DLL_SRC = sys.argv[1]
print("DLL:", racemod.DT_DLL_SRC)
sys.argv = ["hudsim.py"]
runpy.run_path(r"D:\Projects Overflow\City Racing Work\hudsim.py", run_name="__main__")
