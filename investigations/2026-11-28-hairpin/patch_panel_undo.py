r"""patch_panel_undo.py - 2026-11-28 hairpins follow-up: a default-on extra is ticked only when the panel OPENS;
"Undo changes" (and the reload) shows the saved settings exactly (re-tools\crpanel_test.py's Undo / Preview checks
failed with it re-ticked, and Undo meaning "back to what is installed" is the clearer rule). Atomic: backup once ->
temp -> py_compile -> child test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-hairpin")
SRC = os.path.join(ROOT, "crpanel.py")

SUBS = [
    ('''        self.apply_theme()
        self.load_saved()
        self.refresh_installed()''',
     '''        self.apply_theme()
        self.load_saved(fresh=True)
        self.refresh_installed()'''),
    ('''    def load_saved(self):
        sv = self.saved()''',
     '''    def load_saved(self, fresh=False):
        """the saved settings into the widgets; fresh (the panel opening) also ticks DEFAULT_ON extras that no Apply
        has seen yet - Undo / reload (fresh False) show the saved settings exactly"""
        sv = self.saved()'''),
    ('''        for name in DEFAULT_ON:
            if name in self.check and name not in sv["known"] and name not in sv["extras"]:''',
     '''        for name in DEFAULT_ON if fresh else ():
            if name in self.check and name not in sv["known"] and name not in sv["extras"]:'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "fresh=True" not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_undo.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:70]
        s = s.replace(old, new)
    tmp = SRC + ".undo.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    probe = "import inspect;print('fresh param', 'fresh' in inspect.signature(m.Panel.load_saved).parameters)"
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
