import runpy, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
racemod.DT_DLL_SRC = r"C:\Program Files (x86)\GameTop.com\City Racing RE\crdrive.dll"
sys.argv = ["drivesim2.py"]
runpy.run_path(r"D:\Projects Overflow\City Racing Work\drivesim2.py", run_name="__main__")
