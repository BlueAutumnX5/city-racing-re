r"""patch_panel_dirty_width.py - follow-up to patch_panel_solids_dirty.py: the cut text alone still widened the window
by ~100 px. Now the label asks for NO width (width=1, fill/expand): it only takes the space left between the buttons
and wraps to it (wraplength follows its real width). Atomic as usual."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

OLD = '''        self.dirty_lbl = tk.Label(af, text="", font=("Segoe UI", 9, "bold"), fg=self.T["warn"])
        self.dirty_lbl.pack(side="left", padx=10)
'''
NEW = '''        # width=1 + fill/expand: it never asks for width (a long list used to widen the whole window, player 11-28)
        self.dirty_lbl = tk.Label(af, text="", font=("Segoe UI", 9, "bold"), fg=self.T["warn"], width=1,
                                  anchor="w", justify="left")
        self.dirty_lbl.pack(side="left", padx=10, fill="x", expand=True)
        self.dirty_lbl.bind("<Configure>", lambda e: self.dirty_lbl.configure(wraplength=max(e.width - 4, 50)))
'''


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "never asks for width" not in s, "already patched"
    assert s.count(OLD) == 1
    bak = os.path.join(INV, "crpanel_before_dirty_width.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    s = s.replace(OLD, NEW)
    tmp = SRC + ".dw.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);print('import ok')" % (ROOT, tmp)],
                       capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
