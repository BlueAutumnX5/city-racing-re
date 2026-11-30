r"""patch_panel_racers.py - the "Racer driving" radio buttons (Blind / Reckless / Aware) in crpanel.py (2026-11-14
evening), ATOMICALLY (temp file + py_compile + os.replace: the panel may be open). Refuses if already applied."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "crpanel.py")
s = open(P, encoding="utf-8").read()
if "class RadioControl" in s:
    sys.exit("already applied")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:90])
    s = s.replace(a, b)


# 1. the row's texts
rep('''    "smarttraffic": ("Smart traffic", ''', '''    "smartracers": ("Racer driving", "Blind = the shipped racers; Reckless / Aware look ahead.",
                    "How the race opponents drive round other cars.\\n\\n"
                    "Blind (shipped): the original racers. They only see the first car right on their line and swerve "
                    "at the last moment - never braking. This is what makes races such chaos.\\n\\n"
                    "Reckless: they look about 2.5 seconds ahead at every car near them (traffic, police, other "
                    "racers), pick an overtaking line early and swerve round, but never lift off. Boxed in with no "
                    "gap, they take the least bad line flat out.\\n\\n"
                    "Aware: the same, and when there is no gap they brake - follow the car ahead, or stop short of "
                    "a car crossing in front.\\n\\n"
                    "Both still race YOU: they never move out of your way, so they can bump and block you. Needs the "
                    "real drivetrain (crdrive.dll)."),
    "smarttraffic": ("Smart traffic", ''')
# 2. where it sits
rep('''"policeeyes", "smartpolice", "policedmg", "smarttraffic")),)),''',
    '''"policeeyes", "smartpolice", "policedmg", "smarttraffic", "smartracers")),)),''')
# 3. its value (the mode) like the sliders, so it is saved, compared and applied with them
rep('''VALUE_ROWS = {
    "gravity": ("Gravity", 0.01, "%.2f"),''', '''VALUE_ROWS = {
    "smartracers": ("Racer driving", 1, "%.0f"),
    "gravity": ("Gravity", 0.01, "%.2f"),''')
rep('''# slider settings for valued extras besides the physics rate: label, step, format''',
    '''# extras shown as radio buttons instead of a tick box: (text, mode or None = the extra off, tip)
RADIO_ROWS = {
    "smartracers": (("Blind (shipped)", None, "The original racers: they swerve at the last moment round the first car "
                                              "on their line and never brake. The chaos."),
                    ("Reckless", 1, "They see cars about 2.5 s ahead and swerve round early - but never lift off."),
                    ("Aware", 2, "They see cars about 2.5 s ahead, swerve round early, and brake when there is no "
                                 "gap. They still race you.")),
}
# slider settings for valued extras besides the physics rate: label, step, format''')
# 4. the control
rep('''class ValueControl:''', '''class RadioControl:
    """Radio buttons for an extra with modes (smartracers: Blind / Reckless / Aware). The first button is the extra
    OFF (its tick variable False), the others ON with that mode. Speaks ValueControl's language (set / value / valid,
    ghost, entry, var) so saving, comparing and applying treat it like a slider; it follows its tick variable, so when
    another row unticks it (a needed extra switched off) the buttons show Blind."""

    class _NoEntry:
        def configure(self, **kw):
            pass

    def __init__(self, check, choices, on_change):
        self.check, self.on_change = check, on_change
        self.mode = next(m for _, m, _ in choices if m is not None)
        self.var = tk.StringVar(value="off")
        self.ghost, self.entry, self.lbl = False, RadioControl._NoEntry(), None
        check.trace_add("write", lambda *a: self._show())

    def _show(self):
        self.var.set(str(int(self.mode)) if self.check.get() else "off")

    def picked(self):
        v = self.var.get()
        if v == "off":
            self.check.set(False)
        else:
            self.mode = int(v)
            self.check.set(True)
        self.on_change()

    def set(self, v):
        if v is not None:
            self.mode = int(round(float(v)))
        self._show()

    def value(self):
        return float(self.mode)

    def valid(self):
        return True


class ValueControl:''')
# 5. the row
rep('''        for name in names:
            title, short, long = EXTRA.get(name, (name, "", ""))
            v = tk.BooleanVar()''', '''        for name in names:
            title, short, long = EXTRA.get(name, (name, "", ""))
            if name in RADIO_ROWS:
                self._radio_row(ef, r, name, title, short, long)
                r += 1
                continue
            v = tk.BooleanVar()''')
rep('''    def _valued_row(self, f, name, row=0):''', '''    def _radio_row(self, ef, r, name, title, short, long):
        v = tk.BooleanVar()
        self.check[name] = v
        ctl = self.v_extra[name] = RadioControl(v, RADIO_ROWS[name], self._changed)
        f = ttk.Frame(ef)
        f.grid(row=r, column=0, columnspan=2, sticky="w", padx=6, pady=(3, 0))
        lbl = ttk.Label(f, text=title + ":")
        lbl.pack(side="left", padx=(0, 8))
        ctl.lbl = lbl
        Tip(lbl, long)
        for text, mode, tip in RADIO_ROWS[name]:
            rb = ttk.Radiobutton(f, text=text, variable=ctl.var, value="off" if mode is None else str(mode),
                                 command=ctl.picked)
            rb.pack(side="left", padx=(0, 10))
            Tip(rb, tip + "\\n\\n" + long)
        dl = ttk.Label(f, text=short, style="Small.TLabel")
        dl.pack(side="left", padx=(6, 0))
        Tip(dl, long)
        il = ttk.Label(ef, text="", style="Small.TLabel", width=24)
        il.grid(row=r, column=2, sticky="e", padx=6, pady=(3, 0))
        Tip(il, "What the installed game.exe has right now.")
        self.inst[name] = il

    def _valued_row(self, f, name, row=0):''')

tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as fh:
    fh.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("crpanel.py: Racer driving radio row added")
