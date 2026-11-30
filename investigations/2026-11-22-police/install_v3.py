"""install_v3.py - racerchase v3 (the state block moved past the drive log to HL_VA+0x158000) into racemod.py ATOMICALLY: the v2 block text
(racerchase_block_v2.py, as installed) is replaced by racerchase_block.py; backup, temp, py_compile, a child process
test-IMPORTS the temp and builds the extra, only then os.replace. 2026-11-22."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
RM = os.path.join(ROOT, "racemod.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(RM, encoding="utf-8").read()
v1 = open(os.path.join(HERE, "racerchase_block_v2.py"), encoding="utf-8").read()
v2 = open(os.path.join(HERE, "racerchase_block.py"), encoding="utf-8").read()
assert v1 != v2, "the block is unchanged"
n = src.count(v1)
if n != 1:
    sys.exit(f"the installed v1 block is found {n} times in racemod.py - nothing written")
shutil.copy2(RM, os.path.join(HERE, "racemod_before_racerchase_v3.py"))
src = src.replace(v1, v2, 1)

tmp = RM + ".tmp_racerchase3.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("racemod_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("racemod_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
pl = m.PATCHES["racerchase"]
assert len(pl) == 14, len(pl)
assert any(va == 0x00423346 for va, *_ in pl), "GO door"
assert m.PC_STATE == m.HL_VA + 0x158000 and m.PC_HEAT == m.HL_VA + 0x158010, hex(m.PC_STATE)
for mask in range(8):
    m.set_chase_mask(mask)
    assert len(m.PATCHES["racerchase"]) == 14
print("child import OK:", len(pl), "patches, cave", hex(pl[0][0]), len(pl[0][2]), "bytes; masks 0..7 build")
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp racemod does NOT import - racemod.py left untouched")
os.replace(tmp, RM)
print("racemod.py updated (backup: racemod_before_racerchase_v3.py)")
