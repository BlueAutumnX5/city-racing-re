r"""patch_panel_fastrays.py - the `fastrays` radio row in crpanel.py (2026-11-15), ATOMICALLY (temp file, compile,
os.replace). Run once; refuses if already applied."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(HERE, "crpanel.py")
s = open(P, encoding="utf-8").read()
if '"fastrays":' in s:
    sys.exit("already applied")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:90])
    s = s.replace(a, b)


rep('''    "rayfast": ("Faster physics", ''', '''    "fastrays": ("Faster rays", "Each ray checks only the objects near it, not the whole city.",
                 "Every car checks the ground under each wheel every physics step, and the 2005 physics library "
                 "answers each check by looping over EVERY object in the city (about 800-1100 of them). Even with "
                 "'Faster physics' that loop was a quarter of the game's main CPU core in your profile.\\n\\n"
                 "With this, objects that cannot move right now (buildings, poles, sleeping props) sit in a map of "
                 "16 m squares, refreshed every physics step; a ray only looks at the squares it crosses, plus "
                 "everything that is moving. The ORIGINAL physics code then does the exact test on that short list, "
                 "in the original order - so every hit is the same as before.\\n\\n"
                 "Check: the original answers every ray (the game drives exactly as before, a bit slower while it "
                 "checks), and the new way runs beside it on a copy; every difference is counted, and "
                 "re-tools\\\\fastrays_watch.py shows the count and the speed of both.\\n"
                 "On: the new way answers.\\n\\n"
                 "Replaces 'Faster physics' (they work on the same code). Needs the real drivetrain (crdrive.dll)."),
    "rayfast": ("Faster physics", ''')
rep('''        ("Physics engine", ("rayfast", "fixedstep", "adaptive")))),''',
    '''        ("Physics engine", ("fastrays", "rayfast", "fixedstep", "adaptive")))),''')
rep('''RADIO_ROWS = {
''', '''RADIO_ROWS = {
    "fastrays": (("Off (shipped)", None, "Every ray loops over every object in the city (or 'Faster physics' does, "
                                         "if ticked)."),
                 ("Check", 2, "The original answers every ray; the new way runs beside it and every difference is "
                              "counted (re-tools\\\\fastrays_watch.py). Use this first."),
                 ("On", 1, "The new way answers: a ray looks only at the objects near it.")),
''')
rep('''VALUE_ROWS = {
''', '''VALUE_ROWS = {
    "fastrays": ("Faster rays", 1, "%.0f"),
''')

tmp = P + ".new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, P)
print("crpanel.py: fastrays row added")
