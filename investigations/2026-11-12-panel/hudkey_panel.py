"""Panel rows for hudkey (2026-11-13): the new 'G hides the HUD' extra in Screen, overlay text back to plain."""
q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
a = t.index('    "overlay": ("Developer overlay",')
b = t.index('    "racers": ("More racers"', a)
t = t[:a] + r'''    "overlay": ("Developer overlay", "FPS, loaded chunks and car count on screen.",
                "Shows the developers' info in a corner of the screen: FPS, loaded map chunks, number "
                "of cars and more.\n\nWith \"G hides the HUD\" ticked, the G key hides it in the game.\n\n"
                "Great for testing. Turn it off for clean videos and screenshots."),
    "hudkey": ("G hides the HUD", "G: everything, then no stats, then a clean picture with no HUD.",
               "The G key, while you drive, for screenshots and videos:\n\n"
               "1st press: the developer stats in the corner hide.\n"
               "2nd press: the whole driving HUD hides too - speedometer, gear, shift bar, minimap, race arrow "
               "and messages - a clean picture.\n"
               "3rd press: everything is back.\n\n"
               "Without the Developer overlay, G simply flips between the HUD and a clean picture. "
               "The pause menu (Esc) always shows. Every new game starts with everything shown."),
''' + t[b:]
o2 = '("birdcam", "camfix", "overlay", "mapicons",'
assert t.count(o2) == 1
t = t.replace(o2, '("birdcam", "camfix", "overlay", "hudkey", "mapicons",')
open(q, "wb").write(t.encode("utf-8"))
print("panel ok")
