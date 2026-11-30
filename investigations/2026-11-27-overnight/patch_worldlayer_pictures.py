r"""patch_worldlayer_pictures.py - World Apply carries the pictures of imported 3D models (2026-11-27).
worldlayer.py took only the two ground pictures into the game's Textures.pak; models imported in the World Editor keep theirs
under Data/Static/Custom/ (like their descriptions and meshes, which the layer already carries). ATOMIC: temp file, py_compile,
a child process imports it, then os.replace. A backup of the old file is kept beside this script."""
import os
import py_compile
import shutil
import subprocess
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
SRC = os.path.join(WORK, "worldlayer.py")
HERE = os.path.dirname(os.path.abspath(__file__))

s = open(SRC, encoding="utf-8").read()
nl = "\r\n" if "\r\n" in s else "\n"


def rep(old, new):
    global s
    old, new = old.replace("\n", nl), new.replace("\n", nl)
    assert s.count(old) == 1, f"expected once: {old[:60]!r} ({s.count(old)})"
    s = s.replace(old, new)


rep('''def ground_plan(data_dir):
    """pictures that differ from the layer, and whether the surface file is new. Pictures are big, so they are only read here."""
    os.makedirs(LAYER_TEX, exist_ok=True)
    ed = payload_map(EDITOR_DATA, "Textures")
    st = payload_map(STOCK_DATA, "Textures")
    new = {}
    for n in PICTURES:
        have = os.path.join(LAYER_TEX, os.path.basename(n))
        old = open(have, "rb").read() if os.path.exists(have) else st[n]
        if ed[n] != old:
            new[n] = ed[n]''',
    '''def custom_pictures(ed, st):
    """pictures the World Editor added for its own models (imported 3D models, 2026-11-27): under Data/Static/Custom/, not shipped"""
    return sorted(n for n in ed if n.lower().startswith(SCALED.lower()) and n not in st)


def ground_plan(data_dir):
    """pictures that differ from the layer, and whether the surface file is new. Pictures are big, so they are only read here."""
    os.makedirs(LAYER_TEX, exist_ok=True)
    ed = payload_map(EDITOR_DATA, "Textures")
    st = payload_map(STOCK_DATA, "Textures")
    new = {}
    for n in list(PICTURES) + custom_pictures(ed, st):
        have = os.path.join(LAYER_TEX, os.path.basename(n))
        old = open(have, "rb").read() if os.path.exists(have) else st.get(n)
        if ed[n] != old:
            new[n] = ed[n]''')

rep('''            have = os.path.join(LAYER_TEX, os.path.basename(n))
            if p == st[n]:''',
    '''            have = os.path.join(LAYER_TEX, os.path.basename(n))
            if p == st.get(n):''')

rep('''    tex, st_tex = payload_map(data_dir, "Textures"), payload_map(STOCK_DATA, "Textures")
    for n in PICTURES:
        tex[n] = st_tex[n]
        have = os.path.join(LAYER_TEX, os.path.basename(n))
        if os.path.exists(have):
            os.remove(have)
    write_objects(data_dir, tex, "Textures")
    surface = os.path.join(os.path.dirname(data_dir), SURFACE)''',
    '''    restore_pictures(data_dir)
    surface = os.path.join(os.path.dirname(data_dir), SURFACE)''')

rep('''def cmd_restore(data_dir, editor_dir=EDITOR_DATA):''',
    '''def restore_pictures(data_dir):
    """the game's Textures.pak as shipped again: the ground pictures back, imported models' pictures out, their layer files gone"""
    tex, st_tex = payload_map(data_dir, "Textures"), payload_map(STOCK_DATA, "Textures")
    for n in PICTURES:
        tex[n] = st_tex[n]
        have = os.path.join(LAYER_TEX, os.path.basename(n))
        if os.path.exists(have):
            os.remove(have)
    for n in custom_pictures(tex, st_tex):
        del tex[n]
        have = os.path.join(LAYER_TEX, os.path.basename(n))
        if os.path.exists(have):
            os.remove(have)
    write_objects(data_dir, tex, "Textures")


def cmd_restore(data_dir, editor_dir=EDITOR_DATA):''')

tmp = SRC + ".new"
open(tmp, "w", encoding="utf-8", newline="").write(s)
py_compile.compile(tmp, doraise=True)
r = subprocess.run([sys.executable, "-c", "import importlib.util as u, importlib.machinery as mc; ld = mc.SourceFileLoader('wl', r'%s'); "
                    "sp = u.spec_from_loader('wl', ld); m = u.module_from_spec(sp); ld.exec_module(m); "
                    "assert callable(m.custom_pictures) and callable(m.restore_pictures) and callable(m.ground_plan); print('child import ok')" % tmp],
                   capture_output=True, text=True, cwd=WORK)
print(r.stdout.strip(), r.stderr.strip())
if r.returncode != 0:
    os.remove(tmp)
    raise SystemExit("child import FAILED: worldlayer.py left as it was")
shutil.copy2(SRC, os.path.join(HERE, "worldlayer.py.before-pictures"))
os.replace(tmp, SRC)
print("worldlayer.py patched (backup: worldlayer.py.before-pictures)")
