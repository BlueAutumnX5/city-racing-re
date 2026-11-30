r"""patch_revneedle.py (2026-11-21): rpmdial - the speed needle shows the speed in reverse too (player: "make the
speedometer turn up if we reverse? currently it is stuck at 0"). Atomic; the temp file must IMPORT first."""
import os
import py_compile
import shutil
import subprocess
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
HERE = os.path.dirname(os.path.abspath(__file__))
s = open(PATH, encoding="utf-8").read()
if "0x0046814B" in s:
    sys.exit("already patched")
a = '''    (0x0046813E, bytes.fromhex("f30f101538855600"), b"\\xf3\\x0f\\x10\\x15" + struct.pack("<I", DT_SETTINGS + 0x40),
     f"speed needle: clamp at {NEEDLE_MAX:g} km/h instead of 180 (same scale past the last number)"),
]
'''
b = '''    (0x0046813E, bytes.fromhex("f30f101538855600"), b"\\xf3\\x0f\\x10\\x15" + struct.pack("<I", DT_SETTINGS + 0x40),
     f"speed needle: clamp at {NEEDLE_MAX:g} km/h instead of 180 (same scale past the last number)"),
    # player 2026-11-21: "make the speedometer turn up if we reverse? currently it is stuck at 0". Reversing,
    # [car+0x7f70] is negative and 0x0046814b..0x00468157 clamped it to 0 (`xorps xmm1,xmm1; comiss xmm1,xmm0; jbe;
    # movaps xmm0,xmm1; jmp 0x468160`). Now xmm0 = max(v, -v) and on into the top clamp at 0x00468158 - the needle
    # shows the speed whichever way the car rolls, like the digits (0x00468201 fabs). xmm1 is not read again before
    # the next call (0x00468176).
    (0x0046814B, bytes.fromhex("0f57c90f2fc876050f28c1eb08"),
     bytes.fromhex("0f57c9" "f30f5cc8" "f30f5fc1" "6690"),
     "speed needle: reversing shows the speed too (|v|, was clamped to 0)"),
]
'''
assert s.count(a) == 1
s = s.replace(a, b)
shutil.copy2(PATH, os.path.join(HERE, "racemod.py.before-revneedle"))
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
chk = subprocess.run([sys.executable, "-c",
                      "import importlib.util as u, importlib.machinery as mc, sys; "
                      "sys.path.insert(0, r'D:\\Projects Overflow\\City Racing Work'); "
                      f"ld = mc.SourceFileLoader('racemod_try', r'{tmp}'); sp = u.spec_from_loader('racemod_try', ld); "
                      "m = u.module_from_spec(sp); ld.exec_module(m); print('imports OK', len(m.PATCHES['rpmdial']))"],
                     capture_output=True, text=True)
print(chk.stdout.strip(), chk.stderr.strip()[-800:])
assert chk.returncode == 0 and "imports OK" in chk.stdout
os.replace(tmp, PATH)
print("racemod.py patched")
