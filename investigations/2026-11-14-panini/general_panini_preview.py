"""General Panini (vertical squeeze) - what it would do to the player's 160 deg view (2026-11-14, parked #10).

The installed `panini` is plain Panini (Sharpless & Postle 2010) with d derived for a 100 deg-tall centre (d 0.544 at
160 deg, 16:9): vertical lines stay straight, and the sides keep the rectilinear height tan(el) x S - so things near the
left / right edges come out TALLER than wide (balls -> eggs). General Panini adds a vertical squeeze t (0..1): the height
at azimuth az is scaled toward the local horizontal scale, so at t = 1 a ball on the horizon stays round everywhere
(the image is conformal along the eye line); in exchange straight horizontal lines above / below the eye line bend more.
A bonus for the game: the source picture the game renders needs less height -> fewer pixels stretched -> sharper.

Scene (angles from the camera): balls of 8 deg on the horizon every 20 deg, poles every 20 deg, a ground grid and a
horizontal beam 25 deg up. Output 16:9.
"""
import math
import os

import numpy as np
from PIL import Image, ImageDraw, ImageFont

FOV, VFOV_C = 160.0, 120.0   # the player's SAVED settings (racemod_state panini: fov 160, vfov 120 -> d 0.215)
W, H = 960, 540
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "general_panini_preview.png")


def panini_x(az, d):
    s = (d + 1) / (d + np.cos(az))
    return s * np.sin(az), s


def inverse_az(x, d):
    k = x * x / (d + 1) ** 2
    disc = k * k * d * d - (k + 1) * (k * d * d - 1)
    clon = (-k * d + np.sqrt(np.maximum(disc, 0))) / (k + 1)
    return np.sign(x) * np.arccos(np.clip(clon, -1, 1))


def d_for(fov, vfov_c, aspect=16 / 9):
    """d so the centre of a fov-wide 16:9 picture is vfov_c tall (as panini.py d_for_vertical)"""
    lo, hi = 0.0, 5.0
    for _ in range(60):
        d = (lo + hi) / 2
        xm, _ = panini_x(math.radians(fov / 2), d)
        if 2 * math.degrees(math.atan(xm / aspect)) > vfov_c:   # centre height too big -> more d
            lo = d
        else:
            hi = d
    return d


def hscale(az, d):
    e = 1e-4
    return (panini_x(az + e, d)[0] - panini_x(az - e, d)[0]) / (2 * e)


def render(t, d):
    xm, _ = panini_x(math.radians(FOV / 2), d)
    ym = xm * H / W
    xs = (np.arange(W) + 0.5) / W * 2 * xm - xm
    ys = ym - (np.arange(H) + 0.5) / H * 2 * ym
    X, Y = np.meshgrid(xs, ys)
    az = inverse_az(X, d)
    _, s = panini_x(az, d)
    k = hscale(az, d) / s                              # local horizontal / vertical scale at the eye line
    tan_el = Y / (s * (1 - t + t * k))
    el = np.arctan(tan_el)
    img = np.zeros((H, W, 3))
    img[:] = (0.55, 0.68, 0.85)                        # sky
    ground = el < 0
    img[ground] = (0.42, 0.40, 0.36)
    # ground grid: lines of constant x and z on a plane 1.5 m below the eye
    with np.errstate(divide="ignore", invalid="ignore"):
        dist = 1.5 / np.maximum(-tan_el, 1e-6)
        gx, gz = dist * np.sin(az), dist * np.cos(az)
        grid = ground & ((np.abs(gx / 4 - np.round(gx / 4)) < 0.02 * dist / 4)
                         | ((np.abs(gz / 4 - np.round(gz / 4)) < 0.02 * dist / 4) & (gz > 0)))
    img[grid] = (0.25, 0.24, 0.22)
    deg = np.degrees
    # a horizontal beam 25 deg up (a straight line in the world: a bridge or a building edge)
    beam = np.abs(deg(np.arctan(tan_el * np.cos(az))) - 25.0) < 0.6   # constant height on a plane ahead
    _ = beam                                         # (drawn in the first try: a confusing arc, left out)
    for c in range(-80, 81, 20):
        pole = (np.abs(deg(az) - c) < 0.5) & (el > np.radians(-12)) & (el < np.radians(30))
        img[pole] = (0.30, 0.20, 0.12)
        ca = math.radians(c)
        cosd = np.cos(el) * np.cos(az - ca)            # angle to the ball's centre (on the horizon)
        ball = np.degrees(np.arccos(np.clip(cosd, -1, 1))) < 4.0
        img[ball] = (0.85, 0.25, 0.20)
    return (np.clip(img, 0, 1) * 255).astype(np.uint8)


def main():
    d = d_for(FOV, VFOV_C)
    font = ImageFont.load_default(size=20)
    tiles = []
    for t, name in ((0.0, "Now (installed): 160 deg, centre 120 deg tall, no squeeze"), (0.5, "General Panini, squeeze 0.5"),
                    (1.0, "General Panini, squeeze 1 (balls round everywhere)")):
        im = Image.fromarray(render(t, d))
        ImageDraw.Draw(im).text((10, 8), name, fill=(255, 255, 255), font=font, stroke_width=2,
                                stroke_fill=(0, 0, 0))
        tiles.append(im)
    sheet = Image.new("RGB", (W, 3 * H + 8), (60, 60, 60))
    for k, im in enumerate(tiles):
        sheet.paste(im, (0, k * (H + 4)))
    sheet.save(OUT)
    print(OUT, f"d {d:.3f}")


if __name__ == "__main__":
    main()
