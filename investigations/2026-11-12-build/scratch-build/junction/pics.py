# Before / after pictures of the junction package, read-only data only.
# after\  = meshes Fix junctions changed in the Editor copy (cargo test junction_pictures -- --ignored)
# new\<case>\ = new strokes laid by the junction pass on the factory map
import sys, os, copy, glob
INV = r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\inv_junction"
sys.path.insert(0, INV)
import render as R
from opac import opacity
import numpy as np
from PIL import Image, ImageDraw
from jlib import pmap, parse, ED, ST

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "pics")
os.makedirs(OUT, exist_ok=True)
R.RA = "tex_RoadsAlphaED.png"  # the Editor mask: placed roads look into its reserved dirt / asphalt spots
R.HERE = INV  # textures live there; render() saves into R.HERE, so pictures are moved after

def fresh(data):
    m = pmap(data, "World")
    w = {"roads": {}, "sect": {}, "walk": {}}
    for n, b in m.items():
        if not n.startswith("Data/Landscape/") or n.count('/') != 3:
            continue
        _, _, part, f = n.split('/')
        k = {"Roads.msh": "roads", "RoadsSectoring.msh": "sect", "SideWalks.msh": "walk"}.get(f)
        if k:
            w[k][part] = parse(b)
    return w

def patched(w, folder):
    w2 = {k: dict(v) for k, v in w.items()}
    for p in glob.glob(os.path.join(folder, "*.msh")):
        name = os.path.basename(p)[:-4]
        part, kind = name[:5], name[6:]
        k = {"Roads": "roads", "RoadsSectoring": "sect"}[kind]
        w2[k][part] = parse(open(p, "rb").read())
    return w2

def opac_img(W, c, half):
    a, expect = opacity(W, c[0], c[1], half=half, px=0.1)
    # grey = opacity; holes inside a road (under 0.75) red, double dirt-darkness (over 0.995 where 202 dirt is) not marked
    g = (np.clip(a, 0, 1) * 255).astype(np.uint8)
    img = np.stack([g, g, g], -1)
    hole = expect & (a < 0.75)
    img[hole] = [255, 40, 40]
    return Image.fromarray(img), float(hole.sum()) * 0.01

def pair(Wb, Wa, c, half, name):
    ims = []
    for W, tag in ((Wb, "b"), (Wa, "a")):
        R.render(W, c[0], c[1], half=half, px=0.1, out="_tmp.png")
        ims.append(Image.open(os.path.join(INV, "_tmp.png")).copy())
    stats = []
    for W in (Wb, Wa):
        im, holes = opac_img(W, c, half)
        ims.append(im)
        stats.append(holes)
    w, h = ims[0].size
    sheet = Image.new("RGB", (w * 2 + 10, h * 2 + 40), (30, 30, 30))
    for k, im in enumerate(ims):
        sheet.paste(im.convert("RGB"), ((k % 2) * (w + 10), 30 + (k // 2) * (h + 10)))
    d = ImageDraw.Draw(sheet)
    d.text((5, 5), f"{name} ({c[0]:.1f}, {c[1]:.1f})  left BEFORE, right AFTER.  bottom: road opacity, red = hole inside a road: {stats[0]:.1f} m2 -> {stats[1]:.1f} m2", fill=(255, 255, 255))
    p = os.path.join(OUT, f"{name}.png")
    sheet.save(p)
    print(p, "holes m2 before/after", stats)

ed = fresh(ED)
after = patched(ed, os.path.join(HERE, "after"))
for name, c in [("fix_cliffA_chain_902_812", (902.3, 812.1)), ("fix_cliffA_T_910_831", (910.0, 830.7)), ("fix_T_826_-501", (826.0, -501.0)), ("fix_T_636_-322", (636.0, -322.0))]:
    pair(ed, after, c, 30, name)
st = fresh(ST)
for case, c in [("tee_asphalt", (180.0, -290.0)), ("tee_dirt", (180.0, -290.0)), ("cross", (178.0, -292.0)), ("chain", (290.0, -200.0))]:
    pair(st, patched(st, os.path.join(HERE, "new", case)), c, 30, "new_" + case)
