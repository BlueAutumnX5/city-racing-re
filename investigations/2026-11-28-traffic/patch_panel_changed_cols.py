r"""patch_panel_changed_cols.py - player 11-28: "make the middle and right side of Changed more readable ... uniform on
the number side" + "move the Yellow 'Changed' from inside the box, to overwrite 'not applied yet'".
Three LEFT-aligned columns (tab stops at 1/3 and 2/3), so every number starts at the same place in its column; the box
title is the yellow bold "Changed:" (the text inside starts with item 1). cget("text") unchanged. Atomic as usual."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

SUBS = [
    ('''    def __init__(self, parent):
        self.text, self.items = "", []
''', '''    def __init__(self, parent, title=None):
        self.text, self.items, self.title = "", [], title
'''),
    ('''            self.t.configure(tabs=(w // 2, "center", w - 2, "right"))
''', '''            self.t.configure(tabs=(w // 3, "left", 2 * w // 3, "left"))   # 3 left-aligned columns
'''),
    ('''            head, _, rest = self.text.partition("\\n")
            t.insert("end", head + "\\n", "head")
            t.insert("end", rest)
''', '''            t.insert("end", self.text.partition("\\n")[2])      # "Changed:" is the box's yellow title
'''),
    ('''        self.t.tag_configure("head", foreground=T["warn"])
''', '''        self.t.tag_configure("head", foreground=T["warn"])
        if self.title is not None:
            self.title.configure(foreground=T["warn"], background=T["bg"] or ttk.Style(self.t).lookup(
                "TLabelframe", "background") or "SystemButtonFace")
'''),
    ('''        cf = ttk.LabelFrame(self, text="Not applied yet")
        cf.pack(fill="both", expand=True, **pad)
        self.dirty_lbl = ChangedBox(cf)
''', '''        ct = tk.Label(self, text="Changed:", font=("Segoe UI", 9, "bold"))
        cf = ttk.LabelFrame(self, labelwidget=ct)
        cf.pack(fill="both", expand=True, **pad)
        self.dirty_lbl = ChangedBox(cf, ct)
'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "3 left-aligned columns" not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_changed_cols.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, (s.count(old), old[:80])
        s = s.replace(old, new)
    tmp = SRC + ".cc.tmp.py"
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
