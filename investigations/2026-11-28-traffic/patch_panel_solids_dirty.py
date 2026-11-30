r"""patch_panel_solids_dirty.py - 2026-11-28 player: (1) the "changed, not applied yet" line widens the WHOLE window the
more it lists; (2) "put the solids on the World and Water instead their new area below".
(1) the line is cut to ~70 characters + "+N more", the full list in its hover tip; (2) the 3 collision sliders go at the
bottom of the existing "World and water" box (no own box). Layout only. Atomic as usual."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

SUBS = [
    # remember the World and water box
    ('''            for box, names in boxes:
                bf = ttk.LabelFrame(page, text=box)
                bf.pack(fill="x", **pad)
                self._extra_rows(bf, az([n for n in names if n in racemod.EXTRAS]))
''', '''            for box, names in boxes:
                bf = ttk.LabelFrame(page, text=box)
                bf.pack(fill="x", **pad)
                self._extra_rows(bf, az([n for n in names if n in racemod.EXTRAS]))
                if box == "World and water":
                    world_box = bf
'''),
    # solids inside it, at its bottom
    ('''        sb = ttk.LabelFrame(pages["The World"], text="Solid around you (collision distances)")
        sb.pack(fill="x", **pad)
        sf = ttk.Frame(sb)
        sf.pack(fill="x", padx=6, pady=3)
        for i, n in enumerate(("physstatic", "physcars", "physlamps")):
            self._valued_row(sf, n, i)
''', '''        r0 = world_box.grid_size()[1]          # the 3 collision sliders at the bottom of "World and water" (player 11-28)
        ttk.Label(world_box, text="Solid around you (collision distances):",
                  font=("Segoe UI", 10, "bold")).grid(
            row=r0, column=0, columnspan=3, sticky="w", padx=6, pady=(8, 0))
        sf = ttk.Frame(world_box)
        sf.grid(row=r0 + 1, column=0, columnspan=3, sticky="w", padx=6, pady=(0, 4))
        for i, n in enumerate(("physstatic", "physcars", "physlamps")):
            self._valued_row(sf, n, i)
'''),
    # dirty line: tip with the full list
    ('''        self.dirty_lbl = tk.Label(af, text="", font=("Segoe UI", 9, "bold"), fg=self.T["warn"])
        self.dirty_lbl.pack(side="left", padx=10)
''', '''        self.dirty_lbl = tk.Label(af, text="", font=("Segoe UI", 9, "bold"), fg=self.T["warn"])
        self.dirty_lbl.pack(side="left", padx=10)
        self._dirty_full = ""
        Tip(self.dirty_lbl, lambda: self._dirty_full)
'''),
    # dirty line: short text, never wider than ~70 characters (it used to widen the whole window)
    ('''        self.dirty_lbl.configure(text=("changed, not applied yet: " + ", ".join(diffs)) if diffs else "")
''', '''        self._dirty_full = ("Changed, not applied yet:\\n- " + "\\n- ".join(diffs)) if diffs else ""
        short = ""
        for i, d in enumerate(diffs):
            more = len(diffs) - i - 1
            cand = (short + ", " + d) if short else d
            if i and len(cand) + (len(f" +{more} more") if more else 0) > 60:
                short += f" +{len(diffs) - i} more"
                break
            short = cand
        self.dirty_lbl.configure(text=("changed, not applied yet: " + short) if diffs else "")
'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "world_box" not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_solids_dirty.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".solids.tmp.py"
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
