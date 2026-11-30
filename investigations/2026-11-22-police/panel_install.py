"""panel_install.py - the "Police chase: [x] You [x] Racers [ ] Traffic" row (racemod `racerchase`, its chase_mask)
into crpanel.py ATOMICALLY: backup, temp copy edited, py_compile, a child process test-IMPORTS the temp (SourceFileLoader
+ exec_module) and checks the tables, only then os.replace. 2026-11-22.

The row: three tick boxes = the mask (1 you, 2 racers, 4 traffic). The extra is ON unless the mask is 'You' alone (=
the shipped game). Traffic is greyed out until the racers are proven live (player: "racers first ... traffic after").
Like RadioControl: the mask is remembered when the extra is off; the boxes follow the extra's tick variable."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
CP = os.path.join(ROOT, "crpanel.py")
HERE = os.path.dirname(os.path.abspath(__file__))
src = open(CP, encoding="utf-8").read()
if "MASK_ROWS" in src:
    sys.exit("the police chase row is already in crpanel.py")
shutil.copy2(CP, os.path.join(HERE, "crpanel_before_policerow.py"))


def swap(old, new):
    global src
    assert src.count(old) == 1, ("anchor", old[:60])
    src = src.replace(old, new, 1)


# 1 the row's texts
swap('''                    "Both still race YOU: they never move out of your way, so they can bump and block you. Needs the "
                    "real drivetrain (crdrive.dll)."),
''', '''                    "Both still race YOU: they never move out of your way, so they can bump and block you. Needs the "
                    "real drivetrain (crdrive.dll)."),
    "racerchase": ("Police chase", "Who the police go after: you, and racers who run people over or ram them.",
                   "Who the police chase.\\n\\n"
                   "You: the original game - they chase you once your wanted level is high enough. Untick it and they "
                   "never start chasing you.\\n\\n"
                   "Racers: a race opponent that runs over a pedestrian (+0.4 wanted) or rams a police car hard (+0.5) "
                   "gets a wanted level of its own, by the same rules as yours. Every police car that sees it (within "
                   "'Police sight', 125 m) chases it. Away from them (past 'Evade distance', 100 m) its wanted level "
                   "drains like yours, and below 0.25 they give up. Caught - a police car right next to it and it "
                   "nearly stopped for 5 seconds - it is OUT OF THE RACE: it stops for good. The next race starts "
                   "clean.\\n\\n"
                   "Traffic: not yet - it comes once the racers are proven in the game.\\n\\n"
                   "Needs the real drivetrain (crdrive.dll)."),
''')
# 2 its place: the racers / traffic / police box (rows are shown A-Z)
swap('''"policeeyes", "smartpolice", "policedmg", "smarttraffic", "smartracers")),)),''',
     '''"policeeyes", "smartpolice", "policedmg", "smarttraffic", "smartracers",
                                        "racerchase")),)),''')
# 3 the tick boxes (after RADIO_ROWS) and the row's name in "changed, not applied yet"
swap('''                    ("Aware", 2, "They see cars about 2.5 s ahead, swerve round early, and brake when there is no "
                                 "gap. They still race you.")),
}
''', '''                    ("Aware", 2, "They see cars about 2.5 s ahead, swerve round early, and brake when there is no "
                                 "gap. They still race you.")),
}
# extras shown as tick boxes that add up to a mask (racerchase: who the police chase): (text, bit, tip, ready)
MASK_ROWS = {
    "racerchase": (("You", 1, "The police chase you, as in the original game. Untick: they never start chasing you.",
                    True),
                   ("Racers", 2, "A racer that runs over a pedestrian or rams a police car hard is chased like you; "
                                 "caught = out of the race.", True),
                   ("Traffic", 4, "Not yet: it comes once the racers are proven in the game.", False)),
}
MASK_STOCK = {"racerchase": 1}          # this mask = the shipped game = the extra off
''')
swap('''    "smartracers": ("Racer driving", 1, "%.0f"),
''', '''    "smartracers": ("Racer driving", 1, "%.0f"),
    "racerchase": ("Police chase", 1, "%.0f"),
''')
# 4 the control (after RadioControl)
swap('''class ValueControl:
''', '''class MaskControl:
    """Tick boxes that add up to one number (racerchase: 1 you, 2 racers, 4 traffic). The extra is ON unless the
    boxes say the shipped game (MASK_STOCK). Speaks ValueControl's language like RadioControl; the mask is
    remembered while the extra is off, and the boxes follow the extra's tick variable (a needed extra unticked ->
    they show the shipped game)."""

    def __init__(self, check, choices, stock, on_change):
        self.check, self.stock, self.on_change = check, stock, on_change
        self.bits = [b for _, b, _, _ in choices]
        self.mode = sum(b for _, b, _, ready in choices if ready)
        self.vars = {b: tk.BooleanVar(value=False) for b in self.bits}
        self.ghost, self.entry, self.lbl = False, RadioControl._NoEntry(), None
        self._quiet = False
        check.trace_add("write", lambda *a: self._show())

    def _show(self):
        m = self.mode if self.check.get() else self.stock
        self._quiet = True
        for b, v in self.vars.items():
            v.set(bool(m & b))
        self._quiet = False

    def picked(self):
        if self._quiet:
            return
        m = sum(b for b, v in self.vars.items() if v.get())
        if m == self.stock:
            self.check.set(False)
        else:
            self.mode = m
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


class ValueControl:
''')
# 5 the row in the extras list
swap('''            if name in RADIO_ROWS:
                self._radio_row(ef, r, name, title, short, long)
                r += 1
                continue
''', '''            if name in RADIO_ROWS:
                self._radio_row(ef, r, name, title, short, long)
                r += 1
                continue
            if name in MASK_ROWS:
                self._mask_row(ef, r, name, title, short, long)
                r += 1
                continue
''')
swap('''    def _valued_row(self, f, name, row=0):
''', '''    def _mask_row(self, ef, r, name, title, short, long):
        v = tk.BooleanVar()
        self.check[name] = v
        ctl = self.v_extra[name] = MaskControl(v, MASK_ROWS[name], MASK_STOCK[name], self._changed)
        f = self.cbs[name] = ttk.Frame(ef)          # the row's widget, as a tick box is for the others
        f.grid(row=r, column=0, columnspan=2, sticky="w", padx=6, pady=(3, 0))
        lbl = ttk.Label(f, text=title + ":")
        lbl.pack(side="left", padx=(0, 8))
        ctl.lbl = lbl
        Tip(lbl, long)
        ctl.boxes = []
        for text, bit, tip, ready in MASK_ROWS[name]:
            cb = ttk.Checkbutton(f, text=text, variable=ctl.vars[bit], command=ctl.picked)
            if not ready:
                cb.state(["disabled"])
            cb.pack(side="left", padx=(0, 10))
            Tip(cb, tip + "\\n\\n" + long)
            ctl.boxes.append(cb)
        dl = ttk.Label(f, text=short, style="Small.TLabel")
        dl.pack(side="left", padx=(6, 0))
        Tip(dl, long)
        il = ttk.Label(ef, text="", style="Small.TLabel", width=24)
        il.grid(row=r, column=2, sticky="e", padx=6, pady=(3, 0))
        Tip(il, "What the installed game.exe has right now.")
        self.inst[name] = il
        ctl._show()

    def _valued_row(self, f, name, row=0):
''')

tmp = CP + ".tmp_policerow.py"
open(tmp, "w", encoding="utf-8", newline="").write(src)
py_compile.compile(tmp, doraise=True)
test = f"""
import sys, importlib.util, importlib.machinery
sys.path.insert(0, {ROOT!r})
loader = importlib.machinery.SourceFileLoader("crpanel_tmp", {tmp!r})
spec = importlib.util.spec_from_loader("crpanel_tmp", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
assert m.EXTRA["racerchase"][0] == "Police chase"
assert [t for t, *_ in m.MASK_ROWS["racerchase"]] == ["You", "Racers", "Traffic"]
assert any("racerchase" in names for _, boxes in m.TABS for _, names in boxes)
assert m.VALUE_ROWS["racerchase"][0] == "Police chase" and hasattr(m, "MaskControl")
print("child import OK: Police chase row, boxes", [t for t, *_ in m.MASK_ROWS["racerchase"]])
"""
r = subprocess.run([sys.executable, "-c", test], capture_output=True, text=True)
print(r.stdout.strip(), r.stderr.strip()[-800:])
if r.returncode != 0:
    os.remove(tmp)
    sys.exit("the temp crpanel does NOT import - crpanel.py left untouched")
os.replace(tmp, CP)
print("crpanel.py updated (backup: crpanel_before_policerow.py)")
