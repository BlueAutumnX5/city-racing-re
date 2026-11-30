"""install_panel.py - the Control Panel's "Debug recorder" tick box (racemod `recorder`) into crpanel.py ATOMICALLY:
backup, temp copy edited, py_compile, a child process test-IMPORTS the temp and checks the tables, only then os.replace.
(panelcheck_tidy.py then builds the panel off-screen.) 2026-11-26."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
CP = os.path.join(ROOT, "crpanel.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(CP, encoding="utf-8").read()
assert '"recorder":' not in src, "already installed"

ENTRY = '''    "recorder": ("Debug recorder (for Claude)", "While you play, write what happens to a log Claude can read. F9 marks a moment.",
                 "For finding bugs together. While this is on, every play session is written to a text file in the "
                 "game's folder: Play logs\\\\<date> <time>.log. It records your driving (speed, gear, wanted level, "
                 "lightbar, where you are) twice a second; the cars near you once a second (what each one is doing, "
                 "how fast, the ground and road under it); when a car gets stuck; what the police do (who is blamed, "
                 "chased, caught, and why a chase ends); what racers and traffic decide (dodge, hold, go around); slow "
                 "frames and pauses; and a last line when the game closes normally - if that line is missing, the game "
                 "crashed.\\n\\n"
                 "Press F9 when you see something odd: it beeps and marks the moment, and Claude reads what happened "
                 "around it.\\n\\n"
                 "The files stay on your PC (about 1-2 MB per hour). Nothing shows on screen. Turn it off when you do "
                 "not need it."),
'''
anchor = '''            "dislike it - if the game acts strange with it on, turn it off."),
}
'''
assert src.count(anchor) == 1, "EXTRA end"
src = src.replace(anchor, anchor[:-2] + ENTRY + "}\n", 1)
old_box = '''    ("Miscellaneous", (
        ("Everything else", ("racereset", "nodamage", "boardkeep", "boardbridge", "keeplivery", "quietexit", "laa")),)),'''
assert src.count(old_box) == 1, "Miscellaneous tab"
src = src.replace(old_box, '''    ("Miscellaneous", (
        ("Everything else", ("racereset", "nodamage", "boardkeep", "boardbridge", "keeplivery", "quietexit", "laa")),
        ("For Claude (debugging)", ("recorder",)))),''', 1)

shutil.copy2(CP, os.path.join(HERE, "crpanel_before_recorder.py"))
tmp = CP + ".tmp_recorder.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("crpanel_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("crpanel_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
name, short, long = m.EXTRA["recorder"]
assert name.startswith("Debug recorder") and "F9" in short and "Play logs" in long, (name, short)
boxes = [b for t, bs in m.TABS for b in bs]
assert ("For Claude (debugging)", ("recorder",)) in boxes, boxes[-2:]
import racemod
missing = [x for x in racemod.EXTRAS if x not in m.EXTRA]
assert not missing, missing
print("child import OK:", name, "| box under Miscellaneous; every racemod extra has a panel entry")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp crpanel does NOT import - crpanel.py left untouched")
os.replace(tmp, CP)
print("crpanel.py updated (backup: crpanel_before_recorder.py)")
