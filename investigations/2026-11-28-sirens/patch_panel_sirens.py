r"""patch_panel_sirens.py - 2026-11-28: the `sirens` extra on the panel (Sound box): "Police sirens: one per car".
Atomic: backup once -> temp -> py_compile -> child test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-sirens")
SRC = os.path.join(ROOT, "crpanel.py")

TEXT = '''    "sirens": ("Police sirens: one per car", "Every chasing police car has its own siren that moves with it.",
               "In the original game there was ONE siren for all police: the first chasing car got it, it was placed "
               "where that car was when it started and never moved with it, and only within 50 m of you.\\n\\n"
               "Now every chasing police car has its own siren that follows it as it drives (with the real Doppler "
               "effect as it passes), heard up to 300 m away and fading out over the last 50 m. Each one keeps the "
               "original sound: the game's two siren clips in turn, each at a random pitch like the original "
               "(about 2.5 s of siren, then a short pause). When a chase ends the siren fades out.\\n\\n"
               "Needs Real echoes (it is ticked for you) and the real drivetrain (crdrive.dll). New on 2026-11-28: "
               "checked against the game's code and real DirectSound, not yet heard in the game - tell Claude how "
               "it sounds."),
'''

SUBS = [
    ('''    "echoes": ("Real echoes", ''', TEXT + '''    "echoes": ("Real echoes", '''),
    ('''        ("Sound", ("carsounds", "engineloop", "newaudio", "echoes")),)),''',
     '''        ("Sound", ("carsounds", "engineloop", "newaudio", "echoes", "sirens")),)),'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert '"sirens": ("Police sirens' not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_sirens.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".sirens.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    probe = ("print('row', m.EXTRA['sirens'][0]); print('in Sound', any('sirens' in b[1] for t in m.TABS for b in t[1] "
             "if t[0] == 'Sound')); print('extra known', 'sirens' in m.racemod.EXTRAS)")
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0 or "in Sound True" not in r.stdout:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
