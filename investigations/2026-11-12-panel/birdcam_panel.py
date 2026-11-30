"""Panel rows for birdcam v2: new explanation, Height + Tilt value rows (player 2026-11-12 modal)."""
import io
p = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:70], t.count(a))
    t = t.replace(a, b)


s = t.index('    "birdcam": ("Bird\'s-eye camera",')
e = t.index('    "waterlevel": ("Water level",', s)
t = t[:s] + '''    "birdcam": ("Bird's-eye camera", "C also cycles to a high view behind your car, with the full HUD - drive in it.",
                "One more step on the C key: close, far, third view, bird's-eye, then back to close.\\n\\n"
                "The view sits high above and behind your car and turns with it, so your car's nose always points "
                "up the screen. It does not spin, and the speedometer, minimap and the rest of the HUD stay on. "
                "Height and Tilt below set it (Apply after a change).\\n\\n"
                "The original game's circling view still shows when your car goes under water; C leaves it once "
                "the car is out of the water (only Reset did before). Cutscenes are not affected."),
''' + t[e:]
rep('"blinkers": ("blinkflash", "blinksize")}', '"blinkers": ("blinkflash", "blinksize"), "birdcam": ("birdtilt",)}')
rep('    "blinkers": ("Glow when not blinking", 0.05, "%.2f"),\n',
    '    "blinkers": ("Glow when not blinking", 0.05, "%.2f"),\n'
    '    "birdcam": ("Height", 1, "%.0f"),\n'
    '    "birdtilt": ("Tilt", 1, "%.0f"),\n')
i = t.index('    "blinkflash": "How bright a turn signal')
t = t[:i] + ('    "birdcam": "How high above your car the bird\'s-eye view sits, in metres.\\n\\n15 = the default: high '
             'enough to see the junctions around you. Higher shows more of the city, but your car gets smaller. The '
             'car stays at the same place on the screen.",\n'
             '    "birdtilt": "How steeply the bird\'s-eye view looks down, in degrees.\\n\\n47 = the default: you see '
             'the road far ahead. 85 = almost straight down, like old top-down racers; 20 = a flat view from far '
             'behind.",\n') + t[i:]
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("panel rows done")
