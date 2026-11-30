"""Panel rows for carlimit (2026-11-13): 'More cars' in AI Behavior with a Car limit slider; the Traffic cars tip."""
q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in t else "\n"
t = t.replace("\r\n", "\n")


def rq(old, new):
    global t
    assert t.count(old) == 1, (old[:80], t.count(old))
    t = t.replace(old, new)


a = t.index('    "morepolice": ("More police",')
t = t[:a] + r'''    "carlimit": ("More cars", "Room for more than 64 cars at once (traffic, police and racers together).",
                 "The game keeps every car - yours, traffic, police and race opponents - in one list of 64 places. "
                 "This gives it a bigger list (Car limit below, 64..256), so the Traffic cars slider can go past 60 "
                 "and a big spawn distance does not leave your own streets empty.\n\n"
                 "More cars cost frame rate, mostly in the city centre (every car drives and checks the others "
                 "around it). Try 128 first and watch the FPS."),
''' + t[a:]
rq('    "morepolice": ("Police at once", 1, "%.0f"),\n',
   '    "morepolice": ("Police at once", 1, "%.0f"),\n    "carlimit": ("Car limit", 8, "%.0f"),\n')
rq('''(10..60, normal 60). Quiet places (forest, countryside) get fewer, as the map says. Race opponents come on top.\\n\\nThe game cannot hold more than 60 for now.",''',
   '''(10..252, normal 60). Quiet places (forest, countryside) get fewer, as the map says. Race opponents come on top.\\n\\nAbove 60 needs More cars (with its Car limit at least 4 above this); without it the game stops at 64 cars in all.",''')
rq('''                                        "view", "trafspread",''', '''                                        "view", "trafspread", "carlimit",''')
open(q, "wb").write(t.replace("\n", nl).encode("utf-8"))
print("panel: More cars")
