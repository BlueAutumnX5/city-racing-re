r"""patch_dark_line.py (2026-11-20): the engine-smoke darkness rises with the damage and never dips: min(the 11-13 curve
(stock x 1.186), A + B d) with the line through the player's 0.30 at 60 % and 0.35 at 100 %. The straight-line FACTOR
of the first try made 90 % damage darker (0.367) than 100 % (0.35). Atomic; the temp file must IMPORT before it
replaces racemod.py (feedback-import-before-replace)."""
import importlib.machinery as mc
import importlib.util as iu
import os
import py_compile
import shutil
import subprocess
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
HERE = os.path.dirname(os.path.abspath(__file__))
s = open(PATH, encoding="utf-8").read()
if "ES_DARK_A" in s:
    sys.exit("already patched")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:100])
    s = s.replace(a, b)


rep('''# "darkness 0.30 at 60 percent damage, and 0.35 at 100 percent" - same at every speed, parked too). The darkness line
# now goes through those two points; the game's own alpha is (d - 0.25) x 4/3 x 0.65 (0x005697f0, 0x005697ec).
ES_DARK = ((0.6, 0.30), (1.0, 0.35))
_ES_K = [a / ((d - 0.25) * (4.0 / 3.0) * 0.65) for d, a in ES_DARK]
ES_KB = (_ES_K[0] - _ES_K[1]) / (ES_DARK[1][0] - ES_DARK[0][0])     # 1.126 (11-13: 1.372)
ES_KA = _ES_K[0] + ES_DARK[0][0] * ES_KB                           # 1.665 (11-13: 1.872)
''', '''# "darkness 0.30 at 60 percent damage, and 0.35 at 100 percent" - same at every speed, parked too). The darkness is
# min(the 11-13 curve's darkest = stock alpha x ES_K_HALF, ES_DARK_A + ES_DARK_B d): the game's own alpha is
# (d - 0.25) x 4/3 x 0.65 (0x005697f0, 0x005697ec), so up to ~53 % damage nothing changes (50 % = 0.257 as on 11-13),
# then the player's straight line through their two points - it only ever rises (the 11-13 factor line peaked at 0.369
# around 81 % and fell to 0.325 at 100 %; a factor line through the new points would peak at 0.367 at 86 %).
ES_DARK = ((0.6, 0.30), (1.0, 0.35))
ES_DARK_B = (ES_DARK[1][1] - ES_DARK[0][1]) / (ES_DARK[1][0] - ES_DARK[0][0])     # 0.125 per 1.0 damage
ES_DARK_A = ES_DARK[0][1] - ES_DARK[0][0] * ES_DARK_B                              # 0.225
''')
rep('''        mulss xmm0, dword ptr [0x005697f0]
        mulss xmm0, dword ptr [0x005697ec]
        movss xmm4, dword ptr [{ES2_KA:#x}]
        movaps xmm5, xmm1
        mulss xmm5, dword ptr [{ES2_KB:#x}]
        subss xmm4, xmm5
        minss xmm4, dword ptr [{ES2_KMAX:#x}]
        mulss xmm0, xmm4
        jmp 0x00434aea''', '''        mulss xmm0, dword ptr [0x005697f0]
        mulss xmm0, dword ptr [0x005697ec]
        mulss xmm0, dword ptr [{ES2_KMAX:#x}]
        movss xmm4, dword ptr [{ES2_KB:#x}]
        mulss xmm4, xmm1
        addss xmm4, dword ptr [{ES2_KA:#x}]
        minss xmm0, xmm4
        jmp 0x00434aea''')
rep('''ES2_EVX, ES2_RISE, ES2_GROW, ES2_KA, ES2_KB, ES2_KMAX = (ES2_DATA + 4 * i for i in range(6))''',
    '''ES2_EVX, ES2_RISE, ES2_GROW, ES2_KA, ES2_KB, ES2_KMAX = (ES2_DATA + 4 * i for i in range(6))   # KA / KB: since 11-20
# the darkness line's A (intercept) and B (slope), KMAX the 11-13 factor 1.186''')
rep('''    data2 = struct.pack("<6f", ES_EVERY_X, ES_RISE_MS, ES_GROW_MS, ES_KA, ES_KB, ES_K_HALF)''',
    '''    data2 = struct.pack("<6f", ES_EVERY_X, ES_RISE_MS, ES_GROW_MS, ES_DARK_A, ES_DARK_B, ES_K_HALF)''')
rep('''         f"engine smoke: darkness x min({ES_K_HALF:g}, {ES_KA:.3f} - {ES_KB:.3f} d) - 0.30 at 60 %, 0.35 at 100 % damage"),''',
    '''         f"engine smoke: darkness min(stock x {ES_K_HALF:g}, {ES_DARK_A:g} + {ES_DARK_B:g} d) - 0.30 at 60 %, 0.35 at "
         f"100 % damage, never darker before"),''')

shutil.copy2(PATH, os.path.join(HERE, "racemod.py.before-darkline"))
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
chk = subprocess.run([sys.executable, "-c",
                      "import importlib.util as u, importlib.machinery as mc, sys; "
                      "sys.path.insert(0, r'D:\\Projects Overflow\\City Racing Work'); "
                      f"ld = mc.SourceFileLoader('racemod_try', r'{tmp}'); sp = u.spec_from_loader('racemod_try', ld); "
                      "m = u.module_from_spec(sp); ld.exec_module(m); print('imports OK', len(m.PATCHES['linger']))"],
                     capture_output=True, text=True)
print(chk.stdout.strip(), chk.stderr.strip()[-800:])
assert chk.returncode == 0 and "imports OK" in chk.stdout
os.replace(tmp, PATH)
print("racemod.py patched")
