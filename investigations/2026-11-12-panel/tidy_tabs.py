"""Panel tidy (player 2026-11-12): themed tabs, rows A-Z in every box, World Editor rows in their own box."""
import io
p = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:80], t.count(a))
    t = t.replace(a, b)


# 1. the tab table replaces STAGE2 / NIGHT_TAB
s = t.index("STAGE2 = (")
e = t.index("# more value rows under an extra's own row")
t = t[:s] + '''# The panel's tabs (player 2026-11-12: themed tabs, every box A-Z by the name shown). Each tab: (title, boxes), each box:
# (box title, extras). An extra in racemod.EXTRAS that no box names lands in "Other extras" on the first tab, so none can vanish.
TABS = (
    ("Races & police", (
        ("Race and police extras", ("evade", "racereset", "racergod", "wantedhits", "boardkeep", "morepolice", "racers",
                                    "policefix", "policeeyes", "smartpolice", "policedmg")),)),
    ("Camera & screen", (
        ("Camera and screen", ("birdcam", "camfix", "overlay", "mapicons", "panini", "rpmdial", "view", "shiftbar", "hudfix",
                               "shadows")),)),
    ("Car & physics", (
        ("Your car and the AI cars", ("aigears", "awdfix", "gravity", "nodamage", "keeplivery", "manual", "manpower",
                                      "drivetrain", "realcar", "revboost", "airwheels")),
        ("Physics engine and PC", ("rayfast", "fixedstep", "adaptive", "quietexit", "laa")))),
    ("Sound", (
        ("Sound", ("carsounds", "engineloop", "newaudio", "echoes")),)),
    ("World & water", (
        ("World and water", ("hydrolock", "markskeep", "surfaces", "water", "bridgemarks", "tyresmoke", "waterlevel")),
        ("For World Editor maps (they matter once you Apply world edits)", ("linkpath", "keeplinks", "objup", "tallland")))),
    ("Night & lights", (
        ("Night and headlights (what you tuned live with Night Mode, built into game.exe)",
         ("nightlock", "headlights", "hlcars", "milkyway", "darknight", "revlights", "blinkers")),)),
)


def az(names):
    """Rows A-Z by the name the panel shows (case and apostrophes ignored)."""
    return sorted(names, key=lambda n: EXTRA.get(n, (n,))[0].lower().replace("'", ""))


''' + t[e:]

# 2. the manual gearbox's power row sorts next to the manual gearbox
rep('"manpower": ("Gearbox power",', '"manpower": ("Manual gearbox power",')

# 3. build the tabs from the table
rep('''        nb = self.nb = ttk.Notebook(self)
        nb.pack(fill="both", expand=True, **pad)
        page1, tab2 = ttk.Frame(nb), ttk.Frame(nb)
        page3, page4 = ttk.Frame(nb), ttk.Frame(nb)
        nb.add(page1, text="  Settings  ")
        nb.add(page3, text="  Gameplay  ")
        nb.add(page4, text="  Night & lights  ")
        nb.add(tab2, text="  What it looks like  ")
        self._scrollers = []
        tab1, tab3, tab4 = (self._scroll_page(pg) for pg in (page1, page3, page4))
        self._build_pictures(tab2)
''', '''        nb = self.nb = ttk.Notebook(self)
        nb.pack(fill="both", expand=True, **pad)
        self._scrollers = []
        pages = {}
        for title, _boxes in TABS:
            pg = ttk.Frame(nb)
            nb.add(pg, text=f"  {title}  ")
            pages[title] = self._scroll_page(pg)
        tab2 = ttk.Frame(nb)
        nb.add(tab2, text="  What it looks like  ")
        self._build_pictures(tab2)
        tab1 = pages[TABS[0][0]]
''')

s = t.index('''        # extras
        ef = ttk.LabelFrame(tab1, text="Extras")''')
e = t.index("        self._build_actions(pad)\n")
t = t[:s] + '''        # extras, tab by tab
        placed = {n for _t, boxes in TABS for _b, names in boxes for n in names}
        other = [n for n in racemod.EXTRAS if n not in placed]
        for title, boxes in TABS:
            page = pages[title]
            if other and title == TABS[0][0]:
                boxes = boxes + (("Other extras", tuple(other)),)
            for box, names in boxes:
                bf = ttk.LabelFrame(page, text=box)
                bf.pack(fill="x", **pad)
                self._extra_rows(bf, az([n for n in names if n in racemod.EXTRAS]))
        self._build_calc(pages["Camera & screen"])
        ttk.Label(pages["Night & lights"], style="Small.TLabel", wraplength=900, justify="left",
                  text="Tick what you want and press Apply - then Night Mode (live).bat is not needed any more "
                       "(the live Headlight Sliders still work on top while the game runs). All of them were "
                       "checked in the emulator against the game's own code; the headlight code itself is the "
                       "live v15c you played with. The headlight shader compiles when the first night frame "
                       "is drawn, so the very first night frame can stutter for a moment."
                  ).pack(fill="x", padx=12, pady=4)
        for title, _boxes in TABS[:-1]:
            ttk.Label(pages[title], style="Small.TLabel", wraplength=900, justify="left",
                      text="Every extra is OFF until you tick it and press Apply. Each one was tested in an "
                           "emulator against the game's own code first - try new ones one at a time. Untick + "
                           "Apply puts it back exactly as before."
                      ).pack(fill="x", padx=12, pady=4)
''' + t[e:]

if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("tidy tabs done")
