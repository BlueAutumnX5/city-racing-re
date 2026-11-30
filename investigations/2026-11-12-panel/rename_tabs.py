"""Panel (player 2026-11-12, 2nd pass): tab names AI Behavior / Screen / Driving Dynamics / Sound / The World / Lighting,
and a Miscellaneous tab for rows that fit none of them."""
import io
p = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:80], t.count(a))
    t = t.replace(a, b)


s = t.index("TABS = (\n")
e = t.index("\n)\n\n\ndef az(")
t = t[:s] + '''TABS = (
    ("AI Behavior", (
        ("Racers, traffic and police", ("aigears", "evade", "racergod", "wantedhits", "morepolice", "racers", "policefix",
                                        "policeeyes", "smartpolice", "policedmg")),)),
    ("Screen", (
        ("Camera and screen", ("birdcam", "camfix", "overlay", "mapicons", "panini", "rpmdial", "view", "shiftbar", "hudfix",
                               "shadows")),)),
    ("Driving Dynamics", (
        ("Your car", ("awdfix", "gravity", "manual", "manpower", "drivetrain", "realcar", "revboost", "airwheels")),
        ("Physics engine", ("rayfast", "fixedstep", "adaptive")))),
    ("Sound", (
        ("Sound", ("carsounds", "engineloop", "newaudio", "echoes")),)),
    ("The World", (
        ("World and water", ("hydrolock", "markskeep", "surfaces", "water", "bridgemarks", "tyresmoke", "waterlevel")),
        ("For World Editor maps (they matter once you Apply world edits)", ("linkpath", "keeplinks", "objup", "tallland")))),
    ("Lighting", (
        ("Night and headlights (what you tuned live with Night Mode, built into game.exe)",
         ("nightlock", "headlights", "hlcars", "milkyway", "darknight", "revlights", "blinkers")),)),
    ("Miscellaneous", (
        ("Everything else", ("racereset", "nodamage", "boardkeep", "keeplivery", "quietexit", "laa")),)),''' + t[e:]

rep('self._build_calc(pages["Camera & screen"])', 'self._build_calc(pages["Screen"])')
rep('ttk.Label(pages["Night & lights"],', 'ttk.Label(pages["Lighting"],')
rep('''        for title, _boxes in TABS[:-1]:
            ttk.Label(pages[title],''', '''        for title in (t for t, _b in TABS if t != "Lighting"):
            ttk.Label(pages[title],''')

if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("tab names done")
