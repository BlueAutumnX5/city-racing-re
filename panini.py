r"""panini.py - the Panini projection for City Racing: shader text + a float64 reference model.

The game renders one ordinary (rectilinear) view; `racemod` extra `panini` widens that camera to
PANINI_FOV horizontally and then, after the 3D world and before the HUD, copies the screen into a
full-resolution texture and redraws it through `techPanini` (this file) - so the HUD is never warped.

Panini (Sharpless, Ballard, German 2010): a ray with azimuth phi and cylindrical height h lands at
    S = (d + 1) / (d + cos phi),   X = S sin phi,   Y = S h
Vertical lines stay vertical (X depends on phi only); d = 1 is "standard Panini", d = 0 is
rectilinear. The inverse, used per output pixel, has a closed form (the paper's eq. 7) that
simplifies here to
    k = X^2 / (d + 1)^2,   clon = (-k d + sqrt(1 + k (1 - d^2))) / (k + 1)   ( = cos phi )
and the rectilinear source point is (X, Y) * F with F = G (1 + d / clon), G = Xe / (tanE (d+1)).
The SAME factor F scales x and y, and it depends on X only.

A neat property keeps the camera simple: a rectilinear render with the same horizontal FOV and the
same aspect covers the Panini image's corners exactly, so no overscan is needed.

Coordinates in the shader are texture-space offsets from the centre: cx = u - 0.5 in [-0.5, 0.5];
source u = 0.5 + cx * F(cx), source v = 0.5 + (v - 0.5) * F(cx).

Edges are squeezed (2:1 at 120 deg, 5.8:1 at 160 deg, d = 1): N bilinear taps (N = the edge
squeeze rounded up, 2..8) spread evenly over the pixel's source footprint stop them shimmering;
where the image is magnified (the centre) the taps fall inside one texel = a plain bilinear read.
The centre magnification (1.5x at 120, 3.4x at 160) is the real limit of one rectilinear render:
the only cure is rendering the 3D world at a higher resolution before the warp.
"""
import math

PANINI_FOV = 160.0      # degrees, HORIZONTAL, of the final image (stock game: 113 deg, squeezed)
                        # 120 (2026-09-25): "looks zoomed in" + "jagged, like 1366x768" (centre
                        # upscaled 1.5x = 1280x720 worth of pixels) -> player asked 180 (impossible
                        # with one rectilinear render: tan 90 = inf) -> chose 160 (2026-09-26)
PANINI_VFOV = 100.0     # degrees, VERTICAL at the centre of a 16:9 screen (2026-09-26, player's choice
                        # after the table: d=1 gave 86.7; 100 = sharper centre, sides ~1.5x wide).
                        # With the horizontal fixed, the Panini strength d sets the height, so d is
                        # DERIVED from this (0.544 at 160/100). None = standard Panini (d = 1).
PANINI_SQUEEZE = "hard"  # 2026-11-14 afternoon (player: "that Panini fix makes my car sad now"; modal "F: straight
                        # everywhere"): HUGIN'S HARD SQUEEZE f = (d + cos az) / ((d + 1) cos az) = 1 / (S cos az): the output
                        # height is the flat render's own Y/Z, so EVERY horizontal line is straight (verticals too:
                        # x is still Panini). Measured on the player's screenshot, the car's light bar ~50 deg below
                        # the eye line: t 0 bowed 19 px up, t 0.5 sagged 14 px (the "sad" car), hard = straight. Shapes
                        # on the eye line (width / height, eye_line_wide): plain 1.19x at 40 deg .. 2.67x at the 80 deg
                        # edge, t 0.5 1.09x .. 1.45x, hard 1.13x .. 1.45x - nearly the morning's roundness (the modal
                        # wrongly said "taller"; corrected to the player). In the shader the vertical source
                        # coordinate is scaled by ONE constant, F(0) = Xe / tanE (c0.w). Numbers 0..1 still work:
PANINI_EDGE_FROM = 30.0  # 2026-11-14 evening (player: "make the buildings on the edges not tall, but not making the middle
PANINI_EDGE_BLEND = 1.0  # squished"; modal "Blend 1.0"): with the hard squeeze the far edge column shows only +-17 deg of
                        # height (a building there fills the screen). From the column PANINI_EDGE_FROM deg to the side out
                        # to the edge, the vertical factor fades (smoothstep in the output column) from the hard F(0) to
                        # plain Panini's F(cx), at strength PANINI_EDGE_BLEND at the edge: the edge shows +-29 deg (plain's),
                        # the middle is untouched (the car's lines stay straight). Only with the hard squeeze.
# (the earlier numeric squeeze t, kept for reference:)
#                       General Panini (Sharpless & Postle 2010) vertical squeeze t, 0..1 (2026-11-14, player modal
                        # "Squeeze 0.5: halfway", chosen on the corrected 160/120 picture; first pick 1 was on a wrong
                        # d 0.544 picture): plain Panini keeps the cylinder's height S tan(el), and with
                        # d < 1 the sides come out WIDER than tall (the player's "far sides ~1.5x wide"). The height is
                        # scaled by 1 - t + t k, k = (d cos az + 1) / (d + cos az) = the horizontal / vertical scale on
                        # the eye line (1 at the centre): t = 1 keeps shapes true along the eye line everywhere. Only the
                        # shader's VERTICAL source coordinate changes (source v / (1 - t + t k)); the source the game
                        # renders is the same, so the centre and the sharpness stay; a bit of the source's top /
                        # bottom at the far sides goes unused. 0 = the old shader byte for byte.


def d_for_vertical(fov, vfov, aspect=16 / 9):
    """The Panini d whose image, `fov` wide, is `vfov` tall at the centre of an `aspect` screen:
    the centre height is 2 atan(Xe / aspect), Xe = (d+1) sin(phi) / (d + cos(phi)) falls with d."""
    phi = math.radians(fov / 2)
    target = math.tan(math.radians(vfov / 2)) * aspect
    xe = lambda d: (d + 1) * math.sin(phi) / (d + math.cos(phi))
    if not (xe(1.0) <= target <= math.tan(phi)):
        raise ValueError(f"{vfov} deg tall is not reachable at {fov} deg wide with 0 <= d <= 1 "
                         f"({2 * math.degrees(math.atan(xe(1.0) / aspect)):.1f}.."
                         f"{2 * math.degrees(math.atan(math.tan(phi) / aspect)):.1f})")
    lo, hi = 0.0, 1.0
    for _ in range(80):
        m = (lo + hi) / 2
        lo, hi = (m, hi) if xe(m) > target else (lo, m)
    return (lo + hi) / 2


PANINI_D = 1.0 if PANINI_VFOV is None else d_for_vertical(PANINI_FOV, PANINI_VFOV)
                        # 1 = standard Panini; 0 = rectilinear; keep 0 < d <= 1

RENDER_SCALE = 2.0              # supersampling: the 3D world renders at backbuffer x this
                                 # (3840x2160 on a 1080p screen). 2026-09-26: 1440p first (4/3),
                                 # player: "still weak for this projection" + FPS unchanged
                                 # (CPU-bound) -> 2x. 1.0 = native. Linear factor, both axes.

CHASE_DISTANCE = 0.84          # chase camera distance vs stock (all views that use the chase formula).
                                 # 2026-09-26: at 100 deg tall the car looked "a bit far"; 0.84 = the
                                 # car's on-screen size in the original game (453 vs 540 px/rad).

ARROW_HEIGHT = 82.0             # race arrow: % of the way from the screen centre to the top (stock 90 deg view: 75).
                                 # 2026-11-13 player: "a bit to the top", and it sank as the FOV grew -> kept at
                                 # this place at any vertical FOV.

TECH_NAME = "techPanini"

# ---- the player's settings (2026-09-27, control panel crpanel.py / `racemod.py setup`) ---------
# The four values above are the DEFAULTS. The saved settings live in racemod_state.json under
# "panini" ({"fov", "vfov", "scale", "chase"}) and are applied here at import, so racemod, the
# checkers and verify_install all build the same patch. Limits = what has been proven: the warp
# on the GPU at 120/140/160/170 deg (paninitest.py), supersampling 1.0 / 1.333 / 2.0, and the
# vertical FOV between standard Panini (d = 1) and nearly rectilinear (d = 0.05); supersampling
# 1.0 / 1.333 / 2.0 in play, 4.0 on the GPU.
DEFAULTS = dict(fov=PANINI_FOV, vfov=PANINI_VFOV, scale=RENDER_SCALE, chase=CHASE_DISTANCE, arrow=ARROW_HEIGHT)
LIMITS = dict(fov=(120.0, 170.0), scale=(1.0, 4.0), chase=(0.5, 1.2), arrow=(50.0, 95.0))
# scale up to 4 (player 2026-09-27): GPU-proven at 160 and 170 deg (paninitest, 7680x4320 source,
# 0.0008 px), 265 MB of VRAM at 1080p; 180 deg stays impossible (one flat render: tan 90 = inf).
D_MIN = 0.05


def vfov_range(fov, aspect=16 / 9):
    """(lowest, highest) vertical FOV at the centre reachable at `fov` wide, in whole 0.1 deg."""
    phi = math.radians(fov / 2)
    h = lambda d: 2 * math.degrees(math.atan((d + 1) * math.sin(phi) / (d + math.cos(phi)) / aspect))
    return math.ceil(h(1.0) * 10) / 10, math.floor(h(D_MIN) * 10) / 10


def configure(fov=None, vfov=None, scale=None, chase=None, arrow=None):
    """Set the five settings (None = default) after checking them; raises ValueError."""
    global PANINI_FOV, PANINI_VFOV, PANINI_D, RENDER_SCALE, CHASE_DISTANCE, ARROW_HEIGHT
    fov = float(DEFAULTS["fov"] if fov is None else fov)
    vfov = DEFAULTS["vfov"] if vfov is None else float(vfov)
    scale = float(DEFAULTS["scale"] if scale is None else scale)
    chase = float(DEFAULTS["chase"] if chase is None else chase)
    arrow = float(DEFAULTS["arrow"] if arrow is None else arrow)
    for name, v in (("fov", fov), ("scale", scale), ("chase", chase), ("arrow", arrow)):
        lo, hi = LIMITS[name]
        if not lo <= v <= hi:
            raise ValueError(f"Panini {name} {v:g} is outside {lo:g}..{hi:g}")
    lo, hi = vfov_range(fov)
    if not lo <= vfov <= hi:
        raise ValueError(f"Panini vertical FOV {vfov:g} is outside {lo:g}..{hi:g} at {fov:g} wide")
    d = d_for_vertical(fov, vfov)
    PANINI_FOV, PANINI_VFOV, PANINI_D, RENDER_SCALE, CHASE_DISTANCE = fov, vfov, d, scale, chase
    ARROW_HEIGHT = arrow


def settings():
    return dict(fov=PANINI_FOV, vfov=PANINI_VFOV, scale=RENDER_SCALE, chase=CHASE_DISTANCE, arrow=ARROW_HEIGHT)


def arrow_up():
    """the race arrow's camera-space height (its distance ahead is the game's 0.5) for ARROW_HEIGHT at this vertical
    FOV: on the centre column Panini is rectilinear, so the screen place is up / 0.5 / tan(vfov / 2)"""
    return 0.5 * ARROW_HEIGHT / 100.0 * math.tan(math.radians(PANINI_VFOV / 2))


# ---- sharpness maths for the control panel's calculator (player 2026-09-27: "a calculator ... so I
# can get a high resolution middle image"). At the centre the source point is (X, Y) * F(0) with
# F(0) = Xe / tanE, so the middle of the flat render is ENLARGED by tanE / Xe on screen; with
# supersampling ss the render has ss times the pixels, so the middle is enlarged tanE / (Xe ss):
# above 1 it is soft (fewer rendered pixels than screen pixels), at or below 1 it is pin-sharp.
def centre_ratio(fov, vfov, aspect=16 / 9):
    """Supersampling needed for a 1:1 (pin-sharp) middle at this width/height: tanE / Xe."""
    d = d_for_vertical(fov, vfov, aspect)
    p = params(fov, d)
    return p["tan_e"] / p["xe"]


def vfov_for_ratio(fov, ratio, aspect=16 / 9):
    """The height (vertical FOV) whose middle is pin-sharp at supersampling `ratio`, or None when no
    height in the allowed range (d 0.05..1) does it."""
    phi = math.radians(fov / 2)
    xe = lambda d: (d + 1) * math.sin(phi) / (d + math.cos(phi))
    target = math.tan(phi) / ratio
    if not xe(1.0) <= target <= xe(D_MIN):
        return None
    return 2 * math.degrees(math.atan(target / aspect))


def _saved():
    import json, os
    try:
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "racemod_state.json")) as f:
            return dict(json.load(f).get("panini") or {})
    except Exception:
        return {}


try:
    configure(**{k: v for k, v in _saved().items() if k in DEFAULTS})
except (ValueError, TypeError) as _e:
    print(f"panini: saved settings rejected ({_e}) - using the defaults")
    configure()


def params(fov=None, d=None):
    fov = PANINI_FOV if fov is None else fov
    d = PANINI_D if d is None else d
    if not (0.0 < d <= 1.0):
        raise ValueError("PANINI_D must be in (0, 1]: above 1 the closed-form inverse can hit sqrt(<0)")
    if not (60.0 <= fov <= 170.0):
        raise ValueError("PANINI_FOV must be 60..170 degrees")
    phi = math.radians(fov / 2)
    tan_e = math.tan(phi)
    xe = (d + 1) * math.sin(phi) / (d + math.cos(phi))       # Panini half-width at the edge azimuth
    return dict(fov=fov, d=d, phi=phi, tan_e=tan_e, xe=xe,
                inv2=1.0 / (d + 1) ** 2, g=xe / (tan_e * (d + 1)))


def factor(cx, p):
    """F(cx) in float64 - the reference for the shader."""
    x = 2.0 * cx * p["xe"]
    k = x * x * p["inv2"]
    d = p["d"]
    clon = (-k * d + math.sqrt(1.0 + k * (1.0 - d * d))) / (k + 1.0)
    return p["g"] * (1.0 + d / clon)


def vsqueeze(cx, p, t=None):
    """1 - t + t k at output column cx: the General Panini height scale (k from cos az, float64)"""
    t = PANINI_SQUEEZE if t is None else t
    if t == "hard":
        return factor(cx, p) / factor(0.0, p)          # = 1 / (S cos az) relative to plain Panini
    x = 2.0 * cx * p["xe"]
    k2 = x * x * p["inv2"]
    d = p["d"]
    clon = (-k2 * d + math.sqrt(1.0 + k2 * (1.0 - d * d))) / (k2 + 1.0)
    return 1.0 - t + t * (d * clon + 1.0) / (d + clon)


def edge_c0(p, edge_from=None):
    """the output column (cx, 0..0.5) that sits edge_from degrees to the side"""
    a = math.radians(PANINI_EDGE_FROM if edge_from is None else edge_from)
    d = p["d"]
    return (d + 1) * math.sin(a) / (d + math.cos(a)) / (2.0 * p["xe"])


def edge_weight(cx, p, blend=None, edge_from=None):
    """the share of plain Panini in the vertical factor at output column cx (hard squeeze only): 0 in the middle,
    smoothstep from the edge_from column to blend at the screen edge"""
    blend = PANINI_EDGE_BLEND if blend is None else blend
    c0 = edge_c0(p, edge_from)
    a = min(max((abs(cx) - c0) / (0.5 - c0), 0.0), 1.0)
    return blend * a * a * (3.0 - 2.0 * a)


def vfactor(cx, p, t=None, blend=None):
    """source v offset / output v offset at output column cx: F(cx) / (1 - t + t k); for the hard squeeze F(0), faded
    toward plain Panini's F(cx) near the edges (edge_weight)"""
    t = PANINI_SQUEEZE if t is None else t
    if t == "hard":
        f0 = factor(0.0, p)
        return f0 + edge_weight(cx, p, blend) * (factor(cx, p) - f0)
    return factor(cx, p) / vsqueeze(cx, p, t)


def project(x, y, z, p, t=None, blend=None):
    """a camera-space point (x right, y up, z ahead) -> output (X, Y) in Panini units (centre scale 1, X = +-xe at the
    screen edges): the installed lens, for pictures and checks"""
    t = PANINI_SQUEEZE if t is None else t
    d = p["d"]
    az = math.atan2(x, z)
    c = math.cos(az)
    S = (d + 1) / (d + c)
    X = S * math.sin(az)
    plain = S * y / math.hypot(x, z)
    if t == "hard":
        w = edge_weight(X / (2.0 * p["xe"]), p, blend)
        return X, (y / max(z, 1e-6)) * (1.0 - w) + plain * w
    return X, plain * (1.0 - t + t * (d * c + 1) / (d + c))


def eye_line_wide(az, p, t=None):
    """How many times WIDER than tall a small thing on the eye line looks at azimuth `az` (radians): the
    horizontal scale dX/daz over the vertical one (plain S, x (1 - t + t k), or 1 / cos az for the hard squeeze)"""
    t = PANINI_SQUEEZE if t is None else t
    d, c = p["d"], math.cos(az)
    dx = (d + 1) * (d * c + 1) / (d + c) ** 2
    s = (d + 1) / (d + c)
    if t == "hard":
        w = edge_weight(s * math.sin(az) / (2.0 * p["xe"]), p)
        dy = (1.0 - w) / c + w * s
    else:
        dy = s * (1.0 - t + t * (d * c + 1) / (d + c))
    return dx / dy


def edge_squeeze(p):
    """Source pixels per output pixel, horizontally, at the screen edge (the worst case)."""
    e = 1e-6
    return (0.5 * factor(0.5, p) - (0.5 - e) * factor(0.5 - e, p)) / e


def taps(p, ss=None):
    """Bilinear taps per pixel: enough to cover the edge footprint ~1 SOURCE texel apart (the
    source is RENDER_SCALE times denser than the screen). ps_2_0 has 32 texture slots; 8 is the cap."""
    ss = RENDER_SCALE if ss is None else ss
    return max(2, min(8, math.ceil(edge_squeeze(p) * ss - 1e-9)))


def tap_offsets(n):
    return [(i + 0.5) / n - 0.5 for i in range(n)]


def model(u, v, w_px, p, ss=None):
    """Where output texcoord (u, v) samples the source: ([u of each tap], v). The taps sit evenly
    across the pixel's source footprint [left edge, right edge]. w_px = OUTPUT width."""
    cx = u - 0.5
    f = factor(cx, p)
    su = 0.5 + cx * f
    sv = 0.5 + (v - 0.5) * vfactor(cx, p)
    h = 0.5 / w_px
    left = (cx - h) * factor(cx - h, p)
    right = (cx + h) * factor(cx + h, p)
    return [su + (right - left) * o for o in tap_offsets(taps(p, ss))], sv


def _f(x):
    return f"{x:.9g}"


def technique_text(fov=None, d=None, ss=None, squeeze=None, blend=None):
    """The technique appended to RenderTechniques_20.dat in memory. Same dialect as the game's own
    techGlowScreen: vs_1_1 / ps_2_0 asm blocks, legacy state names. c0 (VS) = (-1/W, 1/H, 0, 0),
    set by the pass code: shifts the quad half a pixel (D3D9 texel/pixel centres) and reaches the
    pixel shader as t1 (the pixel width for the footprint)."""
    fov = PANINI_FOV if fov is None else fov        # resolved now: the settings can change after import
    d = PANINI_D if d is None else d
    sq = PANINI_SQUEEZE if squeeze is None else squeeze
    p = params(fov, d)
    hard = sq == "hard"
    # c0.w: unused (0) before; the hard squeeze's one vertical factor F(0) = Xe / tanE
    c0 =", ".join(_f(x) for x in (0.5, 2 * p["xe"], p["inv2"], factor(0.0, p) if hard else 0.0))
    c1 = ", ".join(_f(x) for x in (1.0, -d, d, p["g"]))
    n = taps(p, ss)
    c3 =", ".join(_f(x) for x in (0.0, 1 - d * d, 1.0, 1.0 / n))    # ps_2_0: ONE constant register per instruction
    offs = tap_offsets(n) + [0.0] * (8 - n)
    c4 = ", ".join(_f(x) for x in offs[:4])
    c5 = ", ".join(_f(x) for x in offs[4:])
    t = "\t"
    # ps_2_0 allows dependent reads 3 deep, and re-using a register as a texld destination counts
    # as another level (X5775). So: every tap's coordinate in its OWN register, then all the texlds
    # in one block (each 1st-order), then the sum. Free at that point: all but r2 (u), r7 (footprint
    # width) and r8 (v).
    comp = "xyzw"
    regs = ["r9", "r10", "r11", "r0", "r1", "r3", "r4", "r5"][:n]
    tap_lines = []
    for i, r in enumerate(regs):
        tap_lines.append(f"mad {r}.x, r7.x, c{4 + i // 4}.{comp[i % 4]}, r2.y")
        tap_lines.append(f"mov {r}.y, r8.y")
    tap_lines += [f"texld {r}, {r}, s0" for r in regs]
    tap_lines += [f"add r9, r9, {r}" for r in regs[1:]]
    tap_code = "".join(f"{t}{t}{t}{l}\n" for l in tap_lines)
    # General Panini: r5.x (the centre column's factor) /= 1 - t + t k, k = (d clon + 1) / (d + clon); r3.x = clon,
    # r4 is free here. c6 = (t, 1 - t). t = 0: nothing emitted (the old shader byte for byte)
    vsq = "" if sq == 0 or hard else "".join(f"{t}{t}{t}{l}\n" for l in (
        "add r4.x, r3.x, c1.z", "rcp r4.x, r4.x", "mad r4.y, r3.x, c1.z, c1.x", "mul r4.x, r4.y, r4.x",
        "mad r4.x, r4.x, c6.x, c6.y", "rcp r4.x, r4.x", "mul r5.x, r5.x, r4.x"))
    c6 = "" if sq == 0 or hard else f"{t}{t}{t}def c6, {_f(sq)}, {_f(1 - sq)}, 0, 0\n"
    # the vertical source offset: x F(cx) (/ squeeze), or x F(0) for the hard squeeze (every horizontal line straight)
    vmul = "c0.w" if hard else "r5.x"
    # hard + edge blend: V = F(0) + w (F(cx) - F(0)), w = blend * smoothstep((|cx| - c0) / (0.5 - c0)); r1.x = cx,
    # r5.x = F(cx), r4 free. c6 = (1 / (0.5 - c0), -c0 / (0.5 - c0), -2, 3), c7.x = blend
    blend = PANINI_EDGE_BLEND if blend is None else blend
    if hard and blend > 0:
        c0e = edge_c0(p)
        vsq = "".join(f"{t}{t}{t}{l}\n" for l in (
            "abs r4.x, r1.x", "mad_sat r4.x, r4.x, c6.x, c6.y", "mul r4.y, r4.x, r4.x", "mad r4.x, r4.x, c6.z, c6.w",
            "mul r4.x, r4.x, r4.y", "mul r4.x, r4.x, c7.x", "add r4.y, r5.x, -c0.w", "mad r4.x, r4.x, r4.y, c0.w"))
        c6 = (f"{t}{t}{t}def c6, {_f(1 / (0.5 - c0e))}, {_f(-c0e / (0.5 - c0e))}, -2, 3\n"
              f"{t}{t}{t}def c7, {_f(blend)}, 0, 0, 0\n")
        vmul = "r4.x"
    lines = f"""
/////////////////////////////////////////////////////////////////
// Panini projection (racemod extra `panini`): {fov:g} deg horizontal, d = {d:g}{(", hard vertical squeeze (straight horizontals)" + (f", edges fade to plain from {PANINI_EDGE_FROM:g} deg x {blend:g}" if blend > 0 else "")) if hard else (f", vertical squeeze {sq:g}" if sq else "")}
/////////////////////////////////////////////////////////////////
technique {TECH_NAME}
{{
{t}pass P0
{t}{{
{t}{t}VertexShader=
{t}{t}asm
{t}{t}{{
{t}{t}{t}vs_1_1
{t}{t}{t}def c1, 0, 1, 0, 0
{t}{t}{t}dcl_position v0
{t}{t}{t}dcl_texcoord v1
{t}{t}{t}slt r0.xy, -v0, v0
{t}{t}{t}slt r1.xy, v0, -v0
{t}{t}{t}add r0.xy, r0, -r1
{t}{t}{t}add oPos.xy, r0, c0
{t}{t}{t}mov oPos.zw, c1.xyxy
{t}{t}{t}mov oT0.xy, v1
{t}{t}{t}mov oT1.xy, c0
{t}{t}}};
{t}{t}PixelShader=
{t}{t}asm
{t}{t}{{
{t}{t}{t}ps_2_0
{t}{t}{t}def c0, {c0}
{t}{t}{t}def c1, {c1}
{t}{t}{t}def c2, 0, -1, 1, 0
{t}{t}{t}def c3, {c3}
{t}{t}{t}def c4, {c4}
{t}{t}{t}def c5, {c5}
{c6}{t}{t}{t}dcl t0.xy
{t}{t}{t}dcl t1.xy
{t}{t}{t}dcl_2d s0
{t}{t}{t}abs r0.x, t1.x
{t}{t}{t}mul r0.y, r0.x, c0.x
{t}{t}{t}add r1.x, t0.x, -c0.x
{t}{t}{t}mad r1.xyz, r0.y, c2, r1.x
{t}{t}{t}mul r2.xyz, r1, c0.y
{t}{t}{t}mul r2.xyz, r2, r2
{t}{t}{t}mul r2.xyz, r2, c0.z
{t}{t}{t}mad r3.xyz, r2, c3.y, c3.z
{t}{t}{t}rsq r4.x, r3.x
{t}{t}{t}rsq r4.y, r3.y
{t}{t}{t}rsq r4.z, r3.z
{t}{t}{t}mul r3.xyz, r3, r4
{t}{t}{t}mad r3.xyz, r2, c1.y, r3
{t}{t}{t}add r4.xyz, r2, c1.x
{t}{t}{t}rcp r5.x, r4.x
{t}{t}{t}rcp r5.y, r4.y
{t}{t}{t}rcp r5.z, r4.z
{t}{t}{t}mul r3.xyz, r3, r5
{t}{t}{t}rcp r5.x, r3.x
{t}{t}{t}rcp r5.y, r3.y
{t}{t}{t}rcp r5.z, r3.z
{t}{t}{t}mad r5.xyz, r5, c1.z, c1.x
{t}{t}{t}mul r5.xyz, r5, c1.w
{t}{t}{t}mul r6.xyz, r1, r5
{t}{t}{t}add r7.x, r6.z, -r6.y
{t}{t}{t}add r2.x, t0.y, -c0.x
{vsq}{t}{t}{t}mul r2.x, r2.x, {vmul}
{t}{t}{t}add r8.y, r2.x, c0.x
{t}{t}{t}add r2.y, r6.x, c0.x
{tap_code}{t}{t}{t}mul r9, r9, c3.w
{t}{t}{t}mov oC0, r9
{t}{t}}};
{t}{t}ZEnable=False;
{t}{t}ZWriteEnable=False;
{t}{t}AlphaBlendEnable=False;
{t}{t}AlphaTestEnable=False;
{t}{t}FogEnable=False;
{t}{t}StencilEnable=False;
{t}{t}CullMode=None;
{t}{t}AddressU[0]=Clamp;
{t}{t}AddressV[0]=Clamp;
{t}{t}MinFilter[0]=Linear;
{t}{t}MagFilter[0]=Linear;
{t}{t}MipFilter[0]=None;
{t}}}
}}
"""
    return lines.replace("\n", "\r\n")


def shader_asm(which, fov=None, d=None, ss=None, squeeze=None, blend=None):
    """The bare vs/ps asm from technique_text (for assembling outside an effect)."""
    txt = technique_text(fov, d, ss, squeeze, blend).replace("\r\n", "\n")
    key = "VertexShader=" if which == "vs" else "PixelShader="
    body = txt.split(key, 1)[1].split("{", 1)[1].split("};", 1)[0]
    return "\n".join(l.strip() for l in body.strip().splitlines()) + "\n"


if __name__ == "__main__":
    p = params()
    print(f"Panini {p['fov']:g} deg horizontal, d = {p['d']:g}: Xe {p['xe']:.6f}, tanE {p['tan_e']:.6f}")
    print(f"centre factor F(0) = {factor(0.0, p):.4f} -> centre magnified {1 / factor(0.0, p):.3f}x")
    print(f"edge squeeze d(src)/d(out) at the edge = {edge_squeeze(p):.3f} x render scale "
          f"{RENDER_SCALE:.4f} -> {taps(p)} taps per pixel; centre upscale after supersampling "
          f"{1 / factor(0.0, p) / RENDER_SCALE:.2f}x")
    print(technique_text())
