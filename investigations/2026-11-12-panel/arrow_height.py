"""Race arrow height that follows the Panini FOV (player 2026-11-13: "make the racing arrow a bit to the top on every
camera angle ... if I use Panini, the Arrow don't follow the camera's FOV, and it will just go lower the more FOV I put";
modal: 82 %, slider under Panini).
The arrow draw 0x0045ea60 puts the arrow at the camera-space point (0, 0.375, 0.5): 36.9 deg above the view axis, 75 %
of the way from the centre to the top in the stock 90 deg view, but only tan(36.9) / tan(vfov / 2) of it with Panini
(43 % at 120 deg). On the centre column Panini is rectilinear, so up = 0.5 x F x tan(vfov / 2) keeps it at F.
The movss at 0x0045eae2 (reads the 0.375 at 0x005691f4) is repointed to PAN_ARROW."""
import io
W = r"D:\Projects Overflow\City Racing Work"


def edit(name, pairs):
    p = W + "\\" + name
    t = io.open(p, encoding="utf-8", newline="").read()
    crlf = "\r\n" in t
    t = t.replace("\r\n", "\n")
    for a, b in pairs:
        assert t.count(a) == 1, (name, a[:70], t.count(a))
        t = t.replace(a, b)
    if crlf:
        t = t.replace("\n", "\r\n")
    io.open(p, "w", encoding="utf-8", newline="").write(t)
    print(name, "done")


edit("panini.py", [
    ("TECH_NAME = \"techPanini\"\n",
     "ARROW_HEIGHT = 82.0             # race arrow: % of the way from the screen centre to the top (stock 90 deg view: 75).\n"
     "                                 # 2026-11-13 player: \"a bit to the top\", and it sank as the FOV grew -> kept at\n"
     "                                 # this place at any vertical FOV.\n\n"
     "TECH_NAME = \"techPanini\"\n"),
    ("DEFAULTS = dict(fov=PANINI_FOV, vfov=PANINI_VFOV, scale=RENDER_SCALE, chase=CHASE_DISTANCE)\n"
     "LIMITS = dict(fov=(120.0, 170.0), scale=(1.0, 4.0), chase=(0.5, 1.2))\n",
     "DEFAULTS = dict(fov=PANINI_FOV, vfov=PANINI_VFOV, scale=RENDER_SCALE, chase=CHASE_DISTANCE, arrow=ARROW_HEIGHT)\n"
     "LIMITS = dict(fov=(120.0, 170.0), scale=(1.0, 4.0), chase=(0.5, 1.2), arrow=(50.0, 95.0))\n"),
    ("def configure(fov=None, vfov=None, scale=None, chase=None):\n"
     "    \"\"\"Set the four settings (None = default) after checking them; raises ValueError.\"\"\"\n"
     "    global PANINI_FOV, PANINI_VFOV, PANINI_D, RENDER_SCALE, CHASE_DISTANCE\n",
     "def configure(fov=None, vfov=None, scale=None, chase=None, arrow=None):\n"
     "    \"\"\"Set the five settings (None = default) after checking them; raises ValueError.\"\"\"\n"
     "    global PANINI_FOV, PANINI_VFOV, PANINI_D, RENDER_SCALE, CHASE_DISTANCE, ARROW_HEIGHT\n"),
    ("    chase = float(DEFAULTS[\"chase\"] if chase is None else chase)\n"
     "    for name, v in ((\"fov\", fov), (\"scale\", scale), (\"chase\", chase)):\n",
     "    chase = float(DEFAULTS[\"chase\"] if chase is None else chase)\n"
     "    arrow = float(DEFAULTS[\"arrow\"] if arrow is None else arrow)\n"
     "    for name, v in ((\"fov\", fov), (\"scale\", scale), (\"chase\", chase), (\"arrow\", arrow)):\n"),
    ("    PANINI_FOV, PANINI_VFOV, PANINI_D, RENDER_SCALE, CHASE_DISTANCE = fov, vfov, d, scale, chase\n",
     "    PANINI_FOV, PANINI_VFOV, PANINI_D, RENDER_SCALE, CHASE_DISTANCE = fov, vfov, d, scale, chase\n"
     "    ARROW_HEIGHT = arrow\n"),
    ("    return dict(fov=PANINI_FOV, vfov=PANINI_VFOV, scale=RENDER_SCALE, chase=CHASE_DISTANCE)\n",
     "    return dict(fov=PANINI_FOV, vfov=PANINI_VFOV, scale=RENDER_SCALE, chase=CHASE_DISTANCE, arrow=ARROW_HEIGHT)\n\n\n"
     "def arrow_up():\n"
     "    \"\"\"the race arrow's camera-space height (its distance ahead is the game's 0.5) for ARROW_HEIGHT at this vertical\n"
     "    FOV: on the centre column Panini is rectilinear, so the screen place is up / 0.5 / tan(vfov / 2)\"\"\"\n"
     "    return 0.5 * ARROW_HEIGHT / 100.0 * math.tan(math.radians(PANINI_VFOV / 2))\n"),
])

edit("racemod.py", [
    ("PAN_CHASE = MOD_VA + 0x820                       # float 0.85 x CHASE_DISTANCE\n",
     "PAN_CHASE = MOD_VA + 0x820                       # float 0.85 x CHASE_DISTANCE\n"
     "# 9. race arrow height (2026-11-13, player: it sank lower the wider the FOV; \"a bit to the top\"). 0x0045ea60 puts\n"
     "#    the arrow at camera-space (0, 0.375, 0.5): 75 % from the centre to the top at stock 90 deg, 43 % at 120 deg.\n"
     "#    The 0.375 read (movss at 0x0045eae2) is repointed to panini.arrow_up(): ARROW_HEIGHT % at any FOV.\n"
     "PAN_ARROW = MOD_VA + 0x824                       # float: the arrow's camera-space height\n"),
    ("            (PAN_CHASE, bytes(4), struct.pack(\"<f\", 0.85 * panini.CHASE_DISTANCE),\n"
     "             \"0.85 x chase distance\"),\n",
     "            (PAN_CHASE, bytes(4), struct.pack(\"<f\", 0.85 * panini.CHASE_DISTANCE),\n"
     "             \"0.85 x chase distance\"),\n"
     "            (0x0045EAE2, bytes.fromhex(\"f30f1005f4915600\"), b\"\\xf3\\x0f\\x10\\x05\" + struct.pack(\"<I\", PAN_ARROW),\n"
     "             f\"race arrow {panini.ARROW_HEIGHT:g} % up the screen at any FOV (own constant, 0.375 is shared)\"),\n"
     "            (PAN_ARROW, bytes(4), struct.pack(\"<f\", panini.arrow_up()),\n"
     "             f\"race arrow camera-space height {panini.arrow_up():.4f} (stock 0.375)\"),\n"),
])

edit("crpanel.py", [
    ("        self.v_chase = ValueControl(f, 3, \"Chase camera\", lo, hi, 0.01, \"%.2f\", d[\"chase\"], \"x\",\n"
     "                                    VALUE_TIPS[\"chase\"], self._changed)\n",
     "        self.v_chase = ValueControl(f, 3, \"Chase camera\", lo, hi, 0.01, \"%.2f\", d[\"chase\"], \"x\",\n"
     "                                    VALUE_TIPS[\"chase\"], self._changed)\n"
     "        lo, hi = panini.LIMITS[\"arrow\"]\n"
     "        self.v_arrow = ValueControl(f, 4, \"Race arrow height\", lo, hi, 1, \"%.0f\", d[\"arrow\"], \"%\",\n"
     "                                    VALUE_TIPS[\"arrow\"], self._changed)\n"),
    ("\"chase\": self.v_chase,\n                \"hz\": self.v_hz,",
     "\"chase\": self.v_chase,\n                \"arrow\": self.v_arrow, \"hz\": self.v_hz,"),
    ("        self.v_chase.set(p[\"chase\"])\n",
     "        self.v_chase.set(p[\"chase\"])\n        self.v_arrow.set(p[\"arrow\"])\n"),
    ("for k in (\"fov\", \"vfov\", \"scale\", \"chase\")},",
     "for k in (\"fov\", \"vfov\", \"scale\", \"chase\", \"arrow\")},"),
    ("    \"chase\": \"How far the chase camera sits behind your car.",
     "    \"arrow\": \"Where the race arrow sits: % of the way from the middle of the screen to the top.\\n\\n82 = the "
     "default, a little above the original game's 75. It stays at this place whatever width or height you give "
     "Panini (before, it sank lower the wider the view). In every view, the bird's-eye too.\",\n"
     "    \"chase\": \"How far the chase camera sits behind your car."),
])
