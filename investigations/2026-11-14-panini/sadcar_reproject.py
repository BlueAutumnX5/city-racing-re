r"""sadcar_reproject.py - the player's own screenshot through other projections (2026-11-14, "that Panini fix makes my
car sad now"). The screenshot is the CURRENT warp of the game's flat (rectilinear) render: 160 deg wide, 120 deg tall
at the centre (Panini d 0.215), General Panini squeeze t 0.5. That warp is known exactly (panini.py), so every output
pixel of a candidate projection -> its ray -> the flat render's point -> where the CURRENT warp put that point -> the
screenshot's pixel. Places the current picture never showed come out dark grey. The HUD (drawn after the warp) gets
bent too - ignore it.

usage: sadcar_reproject.py <screenshot> <out folder>
"""
import math
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import panini

FOV, VFOV, T_NOW = 160.0, 120.0, 0.5
D = panini.d_for_vertical(FOV, VFOV)
P = panini.params(FOV, D)
TAN_E = P["tan_e"]
ASPECT = 16 / 9


def clon_of(x):
    """cos(az) for Panini x (the shader's closed form)"""
    k = x * x * P["inv2"]
    return (-k * D + np.sqrt(1.0 + k * (1.0 - D * D))) / (k + 1.0)


def F(cx):
    return P["g"] * (1.0 + D / clon_of(2.0 * cx * P["xe"]))


def vsq(cx, t):
    c = clon_of(2.0 * cx * P["xe"])
    return 1.0 - t + t * (D * c + 1.0) / (D + c)


# current warp, flat point -> screenshot: x_r = tan(az) needs cx with cx F(cx) = x_r / (2 tanE) (monotonic: a table)
_CX = np.linspace(-0.5, 0.5, 200001)
_SU = _CX * F(_CX)


def flat_to_shot(xr, yr):
    """flat render point (x/z, y/z, y up) -> screenshot texcoords (u, v), NaN where the current picture has none"""
    su = xr / (2 * TAN_E)
    cx = np.interp(su, _SU, _CX, left=np.nan, right=np.nan)
    sv = -yr / (2 * TAN_E / ASPECT)               # source v offset from the centre (down = +)
    v = 0.5 + sv * vsq(cx, T_NOW) / F(cx)
    u = 0.5 + cx
    bad = ~((u >= 0) & (u <= 1) & (v >= 0) & (v <= 1))
    u[bad] = np.nan
    return u, v


def sample(img, u, v):
    h, w, _ = img.shape
    ok = ~np.isnan(u)
    x = np.clip(np.nan_to_num(u) * w - 0.5, 0, w - 1.001)
    y = np.clip(np.nan_to_num(v) * h - 0.5, 0, h - 1.001)
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = (x - x0)[..., None], (y - y0)[..., None]
    a = img[y0, x0] * (1 - fx) + img[y0, x0 + 1] * fx
    b = img[y0 + 1, x0] * (1 - fx) + img[y0 + 1, x0 + 1] * fx
    out = a * (1 - fy) + b * fy
    out[~ok] = 40
    return out.astype(np.uint8)


# ---- candidate projections: output (X, Y) in the same units as Panini's (X = Panini x, centre scale 1) -> ray
def ray_panini(X, Y, t):
    """General Panini as installed (t = squeeze): returns (tan az, rectilinear y = Y/Z)"""
    c = clon_of(X)
    az = np.sign(X) * np.arccos(np.clip(c, -1, 1))
    S = (D + 1) / (D + c)
    k = (D * c + 1) / (D + c)
    tan_el = Y / (S * (1 - t + t * k))            # cylinder height h = tan(elevation)
    return np.tan(az), tan_el / c                   # flat y = h / cos(az)


def ray_rows(X, Y, t, lo, hi):
    """Panini whose squeeze changes with the ROW: t (round shapes) on the eye line, the HARD squeeze (f = 1 / (S cos az):
    the output height = the flat render's height, every horizontal line straight; Hugin 'tops / bottoms') from |Y| = hi
    of the half height on; smoothstep between lo and hi"""
    c = clon_of(X)
    az = np.sign(X) * np.arccos(np.clip(c, -1, 1))
    S = (D + 1) / (D + c)
    f_round = 1 - t + t * (D * c + 1) / (D + c)
    f_straight = (D + c) / ((D + 1) * c)
    a = np.clip((np.abs(Y) / (P["xe"] / ASPECT) - lo) / (hi - lo), 0, 1)
    w = a * a * (3 - 2 * a)
    f = f_round * (1 - w) + f_straight * w
    return np.tan(az), Y / (S * f) / c


def ray_stereo(X, Y):
    """stereographic (conformal), scaled to Panini's centre: r = 2 tan(theta / 2) x s, s so the 160 deg edge matches"""
    phi = math.radians(FOV / 2)
    xe = P["xe"]
    s = xe / (2 * math.tan(phi / 2))
    r = np.hypot(X, Y) / s
    th = 2 * np.arctan(r / 2)
    ang = np.arctan2(Y, X)
    # direction: z forward
    sx, sy, sz = np.sin(th) * np.cos(ang), np.sin(th) * np.sin(ang), np.cos(th)
    return sx / sz, sy / sz


def ray_blend(X, Y, t_h, w):
    """Flex-FOV-like per pixel: Panini (squeeze t_h) on the eye line, stereographic toward the top / bottom: the two
    rays mixed by w(|Y|) (directions, renormalised)"""
    a = ray_panini(X, Y, t_h)
    b = ray_stereo(X, Y)
    va = np.stack([a[0], a[1], np.ones_like(X)])
    vb = np.stack([b[0], b[1], np.ones_like(X)])
    va /= np.linalg.norm(va, axis=0)
    vb /= np.linalg.norm(vb, axis=0)
    m = va * (1 - w) + vb * w
    return m[0] / m[2], m[1] / m[2]


def render(img, fn, W, H):
    xe = P["xe"]
    X = (np.arange(W) + 0.5) / W * 2 * xe - xe
    Y = -((np.arange(H) + 0.5) / H * 2 * xe / ASPECT - xe / ASPECT)
    X, Y = np.meshgrid(X, Y)
    xr, yr = fn(X, Y)
    xr = np.where(np.isfinite(xr), xr, 1e9)
    yr = np.where(np.isfinite(yr), yr, 1e9)
    u, v = flat_to_shot(xr, yr)
    return sample(img, u, v)


def main():
    shot, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    img = np.asarray(Image.open(shot).convert("RGB")).astype(np.float32)
    H, W = img.shape[:2]
    ymax = P["xe"] / ASPECT
    smooth = lambda Y, lo, hi: np.clip((np.abs(Y) / ymax - lo) / (hi - lo), 0, 1) ** 2 * (3 - 2 * np.clip((np.abs(Y) / ymax - lo) / (hi - lo), 0, 1))
    cands = {
        "A_now_t05": lambda X, Y: ray_panini(X, Y, 0.5),
        "B_before_t0": lambda X, Y: ray_panini(X, Y, 0.0),
        "C_stereographic": ray_stereo,
        "D_flex_blend": lambda X, Y: ray_blend(X, Y, 0.5, smooth(Y, 0.15, 0.85)),
        "E_rows_round_eye_straight_edges": lambda X, Y: ray_rows(X, Y, 0.5, 0.15, 0.6),
        "F_hard_everywhere": lambda X, Y: ray_rows(X, Y, 0.5, -1.0, 0.0),
    }
    if len(sys.argv) > 3:
        cands = {k: v for k, v in cands.items() if k[0] in sys.argv[3]}
    for name, fn in cands.items():
        Image.fromarray(render(img, fn, W, H)).save(os.path.join(out, name + ".png"))
        print("wrote", name)
    print(f"d {D:.4f}, Xe {P['xe']:.4f}, tanE {TAN_E:.4f}")


if __name__ == "__main__":
    main()
