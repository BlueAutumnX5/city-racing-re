r"""patch_panel_checkall.py - 2026-11-28 hairpins: the panel box (AI Behavior > Racers, traffic and police, after
"Racer driving"), ticked by default for an installed state that never knew the extra (racemod saves known_extras
since 11-28), and the two checks in checkall. Atomic per file: backup once -> temp -> py_compile -> child
test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-hairpin")

PANEL_TEXT = '''    "hairpins": ("AI follows hairpins (no shortcuts)", "Racers and traffic stay on the road in hairpins and tight corners.",
                 "Racers and traffic no longer take a shortcut across the inside of hairpins and tight corners.\\n\\n"
                 "Racers aim at a point 12-16 m down the road. In a hairpin that point is already round the bend, "
                 "so they drove straight across the inside (up to 6.6 m off the road on your volcano roads). Now, "
                 "only where that line would leave the road, they steer at a nearer point and use the road's width "
                 "like a racing line, and they brake early enough for the bend they really drive. On straights and "
                 "gentle bends nothing changes.\\n\\n"
                 "Traffic planned only about 80 m ahead and planned the next stretch at the last moment, so a turn "
                 "right after it came as a surprise and they cut the corner. Now they plan the next stretch about "
                 "30 m early and add it on, so they see the turn coming like any other.\\n\\n"
                 "Works with every 'Racer driving' choice and with Smart traffic on or off. Needs the real "
                 "drivetrain (crdrive.dll)."),
'''


def patch(name, subs, probe):
    src = os.path.join(ROOT, name)
    s = open(src, encoding="utf-8").read()
    assert "hairpin" not in s, f"{name} already patched"
    bak = os.path.join(INV, name.replace(".py", "_before_hairpins.py"))
    if not os.path.exists(bak):
        shutil.copy2(src, bak)
    for old, new in subs:
        assert s.count(old) == 1, (name, old[:70])
        s = s.replace(old, new)
    tmp = src + ".hairpins.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(name, "->", r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit(f"child import FAILED - {name} untouched")
    os.replace(tmp, src)
    print(name, "patched; backup", bak)


patch("crpanel.py", [
    ('''    "racerchase": ("Police chase", "Who the police go after:''',
     PANEL_TEXT + '''    "racerchase": ("Police chase", "Who the police go after:'''),
    ('''                                        "policeeyes", "smartpolice", "policedmg", "smarttraffic", "smartracers",
                                        "racerchase")),)),''',
     '''                                        "policeeyes", "smartpolice", "policedmg", "smarttraffic", "smartracers",
                                        "hairpins", "racerchase")),)),'''),
    # default-on extras: ticked when the installed state never knew them (racemod saves known_extras since 11-28)
    ('''        return dict(extras=list(s.get("extras", [])), race=race,''',
     '''        return dict(extras=list(s.get("extras", [])), known=list(s.get("known_extras", [])), race=race,'''),
    ('''        for name, v in self.check.items():
            v.set(name in sv["extras"])
        self._ticks = {n for n in sv["extras"] if n in self.check}''',
     '''        for name, v in self.check.items():
            v.set(name in sv["extras"])
        self._ticks = {n for n in sv["extras"] if n in self.check}
        # a NEW extra that should start ticked (player's choice when it was built): ticked until an Apply has seen it,
        # then the saved ticks rule (unticked once = stays unticked). It shows as "changed, not applied yet".
        for name in DEFAULT_ON:
            if name in self.check and name not in sv["known"] and name not in sv["extras"]:
                self.check[name].set(True)'''),
    ('''# The panel's tabs (player 2026-11-12:''',
     '''# extras that start TICKED for an installed state that never knew them (racemod saves known_extras at each Apply)
DEFAULT_ON = ("hairpins",)   # 2026-11-28 player's modal: "Own panel box, on"
# The panel's tabs (player 2026-11-12:'''),
], "print('EXTRA', m.EXTRA['hairpins'][0]); print('DEFAULT_ON', m.DEFAULT_ON);"
   "print('in a box', any('hairpins' in b[1] for t in m.TABS for b in t[1]))")

patch("checkall.py", [
    ('''    ("smart racers door (smartracers)", ["smartracerscheck.py"], False),
''', '''    ("smart racers door (smartracers)", ["smartracerscheck.py"], False),
    ("AI follows hairpins: the two doors (hairpins)", ["hairpincheck.py"], False),
    ("AI follows hairpins: the DLL + the game's route builder (hairpins)", ["hairpindllcheck.py"], False),
'''),
], "print('entries', sum(1 for c in m.CHECKS if 'hairpin' in c[1][0]))")
