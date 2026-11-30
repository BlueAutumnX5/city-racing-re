r"""patch_panel_changed_log.py - 2026-11-28 late, the player's layout (modal answer):
"Make the Control Panel Wide. but keep its original anything untouched, remove log, and make the current log spaces for
'changed, not applied yet'. ... 'Changed: (new line) 1. list  2. of  3. changes [2 centred, 3 on the opposite side]
(new line) 4, 5, 6 ...' ... a new blank space the size of the mods list ... a place for Logs"
+ "make sure it fit perfectly for this 1080p screen and aware of the taskbar".

- the old Log space (bottom left) = the "Changed:" list (ChangedBox): 3 per row, 1 left / 2 centred / 3 right, rows go
  DOWN (scrolls when long), never widens the window; the whole list, no "+N more" and no "and N more rows" cap.
- the Log = a new column on the RIGHT, from under the title row to the bottom, taking all the width that is left.
- the window fills the Windows WORK AREA exactly (SPI_GETWORKAREA = the screen minus the taskbar), measured with the
  real frame (DWM extended frame bounds), re-checked once 300 ms after it shows. The left side keeps its old width.
Atomic as usual."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

CLASS = '''class ChangedBox:
    """The "Changed:" list (player 2026-11-28): where the Log used to be (bottom left), 3 per row - 1 on the left, 2 in
    the centre, 3 on the right - and rows go DOWN (it scrolls when long), so it never widens or grows the window.
    cget("text") gives the plain text, like the Label it replaced (the panel checks read it)."""

    def __init__(self, parent):
        self.text, self.items = "", []
        self.t = tk.Text(parent, height=8, width=1, wrap="none", font=("Segoe UI", 9), state="disabled",
                         relief="flat", borderwidth=0, highlightthickness=0, cursor="arrow", padx=6, pady=4)
        sb = ttk.Scrollbar(parent, command=self.t.yview)
        self.t.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
        self.t.pack(fill="both", expand=True)
        self.t.tag_configure("head", font=("Segoe UI", 9, "bold"))
        self.t.tag_configure("none", font=("Segoe UI", 9, "italic"))
        self.t.bind("<Configure>", self._tabs)
        self._draw()

    def _tabs(self, e=None):
        w = self.t.winfo_width() - 2 * 6          # minus padx
        if w > 40:
            self.t.configure(tabs=(w // 2, "center", w - 2, "right"))

    def cget(self, key):
        return self.text if key == "text" else self.t.cget(key)

    def set_items(self, items):
        items = list(items)
        if items == self.items:
            return
        self.items = items
        rows = ["\\t".join(f"{i + j + 1}. {x}" for j, x in enumerate(items[i:i + 3])) for i in range(0, len(items), 3)]
        self.text = ("Changed:\\n" + "\\n".join(rows)) if items else ""
        self._draw()

    def _draw(self):
        t = self.t
        t.configure(state="normal")
        t.delete("1.0", "end")
        if self.text:
            head, _, rest = self.text.partition("\\n")
            t.insert("end", head + "\\n", "head")
            t.insert("end", rest)
        else:
            t.insert("end", "Nothing changed since the last Apply.", "none")
        t.configure(state="disabled")

    def theme(self, T):
        self.t.configure(background=T["log_bg"], foreground=T["log_fg"])
        self.t.tag_configure("head", foreground=T["warn"])
        self.t.tag_configure("none", foreground=T["small"])


class Panel(tk.Tk):
'''

SUBS = [
    ("class Panel(tk.Tk):\n", CLASS),
    # the actions row: no changed-line any more (it lives where the Log was)
    ('''                            "log below says when it's done. Your settings are saved only if it worked.")
        # width=1 + fill/expand: it never asks for width (a long list used to widen the whole window, player 11-28)
        self.dirty_lbl = tk.Label(af, text="", font=("Segoe UI", 9, "bold"), fg=self.T["warn"], width=1,
                                  anchor="w", justify="left")
        self.dirty_lbl.pack(side="left", padx=10, fill="x", expand=True)
        self.dirty_lbl.bind("<Configure>", lambda e: self.dirty_lbl.configure(wraplength=max(e.width - 4, 50)))
        self._dirty_full = ""
        Tip(self.dirty_lbl, lambda: self._dirty_full)
''', '''                            "Log on the right says when it's done. Your settings are saved only if it worked.")
        self._dirty_full = ""
'''),
    # bottom left = Changed:, right column = Log
    ('''        # log
        lf = ttk.LabelFrame(self, text="Log")
        lf.pack(fill="both", expand=True, **pad)
        self.log = tk.Text(lf, height=8, wrap="word", font=("Consolas", 9), state="disabled",
                           background="#fbfbfb")
''', '''        # where the Log was: what you changed and haven't applied yet (player 11-28)
        cf = ttk.LabelFrame(self, text="Not applied yet")
        cf.pack(fill="both", expand=True, **pad)
        self.dirty_lbl = ChangedBox(cf)
        Tip(self.dirty_lbl.t, "What you changed in this window but haven't applied yet. Apply builds it into game.exe; "
                              "Undo changes throws it away.")
        # the Log: its own column on the right, taking all the width that is left (player 11-28)
        lf = ttk.LabelFrame(self, text="Log")
        lf.pack(side="right", fill="both", expand=True, before=self.nb, padx=(0, 8), pady=3)
        self.log = tk.Text(lf, height=8, width=30, wrap="word", font=("Consolas", 9), state="disabled",
                           background="#fbfbfb")
'''),
    # theme
    ('''        for w in (self.game_lbl, self.dirty_lbl):
            w.configure(background=root_bg)
        self.dirty_lbl.configure(fg=T["warn"])
''', '''        self.game_lbl.configure(background=root_bg)
        self.dirty_lbl.theme(T)
'''),
    # the whole list
    ('''        diffs += flips if len(flips) <= 5 else flips[:4] + [f"and {len(flips) - 4} more rows"]
''', '''        diffs += flips                       # all of them (player 11-28: the list wraps down, no "more" cap)
'''),
    ('''        self._dirty_full = ("Changed, not applied yet:\\n- " + "\\n- ".join(diffs)) if diffs else ""
        short = ""
        for i, d in enumerate(diffs):
            more = len(diffs) - i - 1
            cand = (short + ", " + d) if short else d
            if i and len(cand) + (len(f" +{more} more") if more else 0) > 60:
                short += f" +{len(diffs) - i} more"
                break
            short = cand
        self.dirty_lbl.configure(text=("changed, not applied yet: " + short) if diffs else "")
''', '''        self.dirty_lbl.set_items(diffs)
        self._dirty_full = self.dirty_lbl.cget("text")
'''),
    # fill the work area exactly
    ('''    def _fit_screen(self):
        """Size the scrolling tabs so the whole window (Apply, Tools and Log included) fits above the
        taskbar, then put the window where all of it is visible."""
        self.update_idletasks()
        need = max(inner.winfo_reqheight() for _, inner in self._scrollers)
        other = self.winfo_reqheight() - max(self.nametowidget(t).winfo_reqheight() for t in self.nb.tabs())
        sh = self.winfo_screenheight()
        h = max(220, min(need, sh - 100 - other))        # 100: taskbar + title bar + a little air
        for c, _ in self._scrollers:
            c.configure(height=h)
        self.update_idletasks()
        x = max(0, (self.winfo_screenwidth() - self.winfo_reqwidth()) // 2)
        y = max(0, (sh - 60 - self.winfo_reqheight()) // 2)
        self.geometry(f"+{x}+{y}")
''', '''    def _work_area(self):
        """The screen minus the taskbar (Windows' work area), in real pixels."""
        r = wt.RECT()
        if ctypes.windll.user32.SystemParametersInfoW(0x30, 0, ctypes.byref(r), 0):     # SPI_GETWORKAREA
            return r.left, r.top, r.right, r.bottom
        return 0, 0, self.winfo_screenwidth(), self.winfo_screenheight() - 48

    def _frame_rects(self):
        """(visible frame, outer window) rectangles: Windows 10/11 windows have invisible borders, the visible
        frame is DWM's extended frame bounds. None, None if not measurable."""
        try:
            hwnd = int(self.wm_frame(), 16)
            o, v = wt.RECT(), wt.RECT()
            ctypes.windll.user32.GetWindowRect(hwnd, ctypes.byref(o))
            if ctypes.windll.dwmapi.DwmGetWindowAttribute(hwnd, 9, ctypes.byref(v), ctypes.sizeof(v)) != 0:
                v = o
            return (v.left, v.top, v.right, v.bottom), (o.left, o.top, o.right, o.bottom)
        except Exception:
            return None, None

    def _fit_screen(self):
        """Fill the work area EXACTLY (player 11-28: "fit perfectly for this 1080p screen and aware of the taskbar"):
        the left side keeps its width, the Log on the right takes the rest, the tabs scroll to fit the height."""
        self.update()                                    # shown: the real frame can be measured
        wl, wtop, wr, wb = self._work_area()
        vis, outer = self._frame_rects()
        cw, ch = self.winfo_width(), self.winfo_height()
        if vis is None or cw <= 1:
            nc_w, nc_h, ox, oy = 2, 32, 0, 0             # a guess; _snap_work corrects it
        else:
            nc_w, nc_h = (vis[2] - vis[0]) - cw, (vis[3] - vis[1]) - ch
            ox, oy = vis[0] - outer[0], vis[1] - outer[1]
        W, H = (wr - wl) - nc_w, (wb - wtop) - nc_h
        other = self.winfo_reqheight() - max(self.nametowidget(t).winfo_reqheight() for t in self.nb.tabs())
        h = max(220, H - other)
        for c, _ in self._scrollers:
            c.configure(height=h)
        self.update_idletasks()
        over = self.winfo_reqheight() - H                # never taller than the work area
        if over > 0:
            for c, _ in self._scrollers:
                c.configure(height=max(220, h - over))
        self.geometry(f"{W}x{H}+{wl - ox}+{wtop - oy}")
        self.after(300, self._snap_work)
'''),
    ('''    def _wheel(self, e):
''', '''    def _snap_work(self):
        """Once shown: move/size so the VISIBLE frame is exactly the work area (corrects the first guess)."""
        vis, outer = self._frame_rects()
        if vis is None:
            return
        wl, wtop, wr, wb = self._work_area()
        dw, dh = (wr - wl) - (vis[2] - vis[0]), (wb - wtop) - (vis[3] - vis[1])
        dx, dy = wl - vis[0], wtop - vis[1]
        if dw or dh or dx or dy:
            self.geometry(f"{self.winfo_width() + dw}x{self.winfo_height() + dh}+{outer[0] + dx}+{outer[1] + dy}")

    def _wheel(self, e):
'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "class ChangedBox" not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_changed_log.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, (s.count(old), old[:80])
        s = s.replace(old, new)
    tmp = SRC + ".cl.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);print('import ok', m.ChangedBox)" % (ROOT, tmp)],
                       capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
