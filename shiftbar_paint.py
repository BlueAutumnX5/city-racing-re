r"""shiftbar_paint.py - paints the shift-light bar in the game's own HUD style (Milestone 3 #13; player 2026-11-06: "Good.
But not using the UI aesthetics of the gameplay"): the speedometer's palette measured from SpeedBar\Main.dds - black
edge, olive bezel #9c9a5a with its inner shade #525131, the navy face, thick cream rounded ticks, the arc's green /
yellow / red with a dark outline. Output: rust/crdrive/src/shiftbar.bgra (512 x 256, A8R8G8B8 bytes), embedded in
crdrive.dll and uploaded as a D3D texture on first use. Three rows of 512 x 64: 0 the bar with its LEDs off, 1 the LEDs
lit, 2 the LEDs flashing (shift now). The layout constants are hud.rs's (BAR_*, LED_*).
Usage: shiftbar_paint.py [preview.png]
"""
import os
import sys

from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "rust", "crdrive", "src", "shiftbar.bgra")
W, ROW, LEDS = 512, 64, 10
LED_X0, LED_STEP, LED_W, LED_H = 58.0, 44.0, 28.0, 34.0       # hud.rs: LED centres LED_X0 + i x LED_STEP
S = 4
BLACK = (0, 0, 0, 255)
# The speedometer quad is drawn with vertex colour 0x80FFFFFF (0x00467eb0 -> 0x0045c7d0): its olive ring, opaque in Main.dds,
# shows at 128 / 255 = 50 %. Player 2026-11-07: the bar's olive must be as see-through as that.
OLIVE_A = 128
BEZEL = (156, 154, 90, OLIVE_A)
SHADE = (82, 81, 49, OLIVE_A)
FACE = (0, 0, 0, 136 * OLIVE_A // 255)          # the speedometer face: black 136 in Main.dds, drawn at 0x80 = 68 on screen (player 2026-11-07: match it)
DOT = (124, 124, 16, OLIVE_A)
CREAM = (248, 248, 176, 255)
GREEN, YELLOW, RED = (0, 176, 0), (208, 200, 0), (224, 16, 16)
FLASH = (255, 64, 40)


def colour(i):
    return GREEN if i < 4 else YELLOW if i < 7 else RED


def layer():
    return Image.new("RGBA", (W * S, ROW * S), (0, 0, 0, 0))


def pill(d, cx, cy, w, h, r, fill):
    d.rounded_rectangle(((cx - w / 2) * S, (cy - h / 2) * S, (cx + w / 2) * S, (cy + h / 2) * S), r * S, fill=fill)


def frame():
    im = layer()
    d = ImageDraw.Draw(im)
    cy = ROW / 2
    pill(d, W / 2, cy, 506, 58, 27, BLACK)
    pill(d, W / 2, cy, 501, 53, 25, BEZEL)
    pill(d, W / 2, cy, 491, 43, 20, SHADE)
    pill(d, W / 2, cy, 487, 39, 18, BLACK)
    pill(d, W / 2, cy, 483, 36, 17, FACE)
    for i in range(LEDS):
        cx = LED_X0 + i * LED_STEP
        pill(d, cx, cy, LED_W, LED_H - 8, 5, (0, 0, 0, 255))
        pill(d, cx, cy, LED_W - 4, LED_H - 12, 4, (46, 46, 40, 255))
        if i:                                            # the dial's small dashes between the big ticks
            pill(d, cx - LED_STEP / 2, cy, 3, 12, 1, DOT)
    return im


def lit(flash):
    im = layer()
    cy = ROW / 2
    for i in range(LEDS):
        c = FLASH if flash else colour(i)
        cx = LED_X0 + i * LED_STEP
        glow = layer()
        pill(ImageDraw.Draw(glow), cx, cy, LED_W + 2, LED_H - 6, 6, c + (150,))
        im.alpha_composite(glow.filter(ImageFilter.GaussianBlur(4 * S / 2)))
        d = ImageDraw.Draw(im)
        pill(d, cx, cy, LED_W, LED_H - 8, 5, (0, 0, 0, 255))
        pill(d, cx, cy, LED_W - 4, LED_H - 12, 4, c + (255,))
        # the cream highlight of the dial's ball and ticks
        hi = tuple(min(255, v + (248 - v) * 2 // 3) for v in c)
        pill(d, cx, cy - 6, LED_W - 12, 4, 2, hi + (255,))
    return im


def main():
    rows = [frame(), lit(False), lit(True)]
    sheet = Image.new("RGBA", (W, 256), (0, 0, 0, 0))
    for k, r in enumerate(rows):
        sheet.paste(r.resize((W, ROW), Image.LANCZOS), (0, k * ROW))
    r, g, b, a = sheet.split()
    raw = Image.merge("RGBA", (b, g, r, a)).tobytes()
    with open(OUT, "wb") as f:
        f.write(raw)
    print(f"{OUT}: {len(raw):,} bytes")
    if len(sys.argv) > 1:
        preview(sheet, sys.argv[1])


def preview(sheet, path):
    """the three states at game size (1080p: 367 x 46) under the real speedometer"""
    main_dds = Image.open(os.path.join(HERE, "extracted", "Textures", "files", "Data", "Interface", "HUD", "SpeedBar",
                                       "Main.dds")).convert("RGBA")
    bg = Image.new("RGBA", (760, 300), (92, 108, 92, 255))
    for k in range(3):
        row = sheet.crop((0, k * ROW, W, (k + 1) * ROW))
        if k:
            base = sheet.crop((0, 0, W, ROW))
            if k == 1:
                keep = Image.new("L", (W, ROW), 0)
                ImageDraw.Draw(keep).rectangle((0, 0, int(LED_X0 + 6.5 * LED_STEP), ROW), fill=255)
                base.paste(row, (0, 0), Image.composite(row.getchannel("A"), Image.new("L", (W, ROW), 0), keep))
            else:
                base.alpha_composite(row)
            row = base
        t = row.resize((367, 46), Image.LANCZOS)
        bg.alpha_composite(t, (10, 20 + k * 70))
    dial = main_dds.resize((256, 256), Image.LANCZOS)
    dial.putalpha(dial.getchannel("A").point(lambda a: a * 128 // 255))   # as the game draws it: vertex alpha 0x80
    bg.alpha_composite(dial, (480, 20))
    bg.convert("RGB").save(path)
    print("preview:", path)


if __name__ == "__main__":
    main()
