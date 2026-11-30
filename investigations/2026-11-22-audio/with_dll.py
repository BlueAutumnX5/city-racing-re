"""with_dll.py <crdrive.dll> <check.py> [args] - run one of the root checks against a chosen crdrive.dll (they load
racemod.DT_DLL_SRC = the Apply path; this points it elsewhere first, so a WIP build is tested without ever touching
the Apply path). 2026-11-22 audio Stage 1."""
import os
import runpy
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, ROOT)
os.chdir(ROOT)
import racemod  # noqa: E402

racemod.DT_DLL_SRC = sys.argv[1]
script = sys.argv[2]
sys.argv = [script] + sys.argv[3:]
runpy.run_path(os.path.join(ROOT, script), run_name="__main__")
