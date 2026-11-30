r"""patch_panel_sliders_move.py - 2026-11-28 player: "why the hell you put the View distance on Traffic behavior? put it
on the fricking appropriate one". Render distance -> its own box on the Screen tab; the three collision distances -> their
own box on The World tab. Values still save through v_extra (layout only). Atomic as usual."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

SUBS = [
    ('''SUB_ROWS = {"view": ("trafcars", "trafspawn", "trafdespawn", "trafrender", "viewdist", "physstatic", "physcars",
                     "physlamps"),''',
     '''SUB_ROWS = {"view": ("trafcars", "trafspawn", "trafdespawn", "trafrender"),'''),
    ('''        self._build_calc(pages["Screen"])
''', '''        self._build_calc(pages["Screen"])
        # the 4 distance sliders (2026-11-28; built by `view`, which stays ticked): where they belong, not under traffic
        vb = ttk.LabelFrame(pages["Screen"], text="View distance")
        vb.pack(fill="x", **pad)
        vf = ttk.Frame(vb)
        vf.pack(fill="x", padx=6, pady=3)
        self._valued_row(vf, "viewdist")
        sb = ttk.LabelFrame(pages["The World"], text="Solid around you (collision distances)")
        sb.pack(fill="x", **pad)
        sf = ttk.Frame(sb)
        sf.pack(fill="x", padx=6, pady=3)
        for i, n in enumerate(("physstatic", "physcars", "physlamps")):
            self._valued_row(sf, n, i)
'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert 'text="View distance"' not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_slidermove.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".move.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);print('view rows', m.SUB_ROWS['view'])" % (ROOT, tmp)],
                       capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
