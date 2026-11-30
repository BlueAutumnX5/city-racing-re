"""install_racemod.py - the `recorder` extra (the debug recorder's on/off, settings +128) into racemod.py ATOMICALLY:
backup, temp, py_compile, a child process test-IMPORTS the temp and checks the extra, only then os.replace. 2026-11-26."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
RM = os.path.join(ROOT, "racemod.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(RM, encoding="utf-8").read()
assert 'PATCHES["recorder"]' not in src, "already installed"

BLOCK = '''
# ---- recorder: the DEBUG RECORDER (player 2026-11-22: "maybe add a debugger in the Control Panel, and we can turn it
# on or off, so you can see my gameplay better and know which function to add/change/delete?"; 11-26: "continue on
# making a super debugger"). One flag crdrive.dll reads (settings +128; +132 = the on-screen line, later): while on,
# every play session is written to `Play logs\\<date> <time>.log` next to game.exe (recorder.rs): your driving 2x/s,
# the cars near you each second (state, remembered state, ground, road), state changes, stuck spots, police events,
# racer / traffic decisions, hitches / pauses, F9 = MARK (+ a beep), a clean EXIT line (missing = a crash). No code
# door of its own: the drivetrain's cr_drive (the player's step) and cr_key (F9) carry it; DllMain writes the EXIT.
REC_ON = DT_SETTINGS + 128
REC_HUD = DT_SETTINGS + 132
assert REC_HUD + 4 <= DT_BASE, "the recorder's settings must stay inside the settings block"
PATCHES["recorder"] = [
    (REC_ON, struct.pack("<I", 0), struct.pack("<I", 1),
     "debug recorder: crdrive.dll writes Play logs\\\\<date> <time>.log while you play (F9 marks a moment)"),
]
'''
anchor = '''PATCHES["aigears"] = [
    (DT_SETTINGS + 8, struct.pack("<I", 0), struct.pack("<I", 1),
     "AI cars (traffic, police, racers) drive through their own gearboxes"),
]
'''
assert src.count(anchor) == 1, "aigears anchor"
src = src.replace(anchor, anchor + BLOCK, 1)
old_x = '"natureobj", "plantseed")\n'
assert src.count(old_x) == 1, "EXTRAS end"
src = src.replace(old_x, '"natureobj", "plantseed", "recorder")\n', 1)
old_r = '"plantseed": ["hlsect"],'
assert src.count(old_r) == 1, "REQUIRES plantseed"
src = src.replace(old_r, '"plantseed": ["hlsect"], "recorder": ["drivetrain"],', 1)

shutil.copy2(RM, os.path.join(HERE, "racemod_before_recorder.py"))
tmp = RM + ".tmp_recorder.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("racemod_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("racemod_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
pl = m.PATCHES["recorder"]
assert len(pl) == 1 and pl[0][0] == m.DT_SETTINGS + 128 and pl[0][2] == b"\\x01\\0\\0\\0", pl
assert "recorder" in m.EXTRAS and m.REQUIRES["recorder"] == ["drivetrain"]
# nothing else writes the recorder's two settings slots
for n, p in m.PATCHES.items():
    for va, o, new, w in p:
        if n != "recorder":
            assert not (va < m.DT_SETTINGS + 136 and va + len(new) > m.DT_SETTINGS + 128), (n, hex(va))
print("child import OK: recorder at", hex(pl[0][0]), "EXTRAS", len(m.EXTRAS), "- no other patch touches +128..+135")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp racemod does NOT import - racemod.py left untouched")
os.replace(tmp, RM)
print("racemod.py updated (backup: racemod_before_recorder.py)")
