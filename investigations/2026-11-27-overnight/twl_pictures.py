r"""twl_pictures.py <scratch folder> - TEST of worldlayer's picture layer for imported models, fully isolated: worldlayer is loaded
here with EVERY folder constant pointed into the scratch folder (the real `World edits` layer and the RE install are never
touched). The "game" is a copy of the factory Textures pair, the "editor" the timport scratch copy (EditorTest), which holds an
imported model's picture."""
import os
import shutil
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
import worldlayer as wl  # noqa: E402

S = sys.argv[1]
EDITOR = r"D:\Projects Overflow\City Racing EditorTest\Data"
if os.path.exists(S):
    shutil.rmtree(S)
target = os.path.join(S, "game", "Data")
os.makedirs(target)
for n in ("Textures.hdr", "Textures.pak"):
    shutil.copy2(os.path.join(wl.STOCK_DATA, n), os.path.join(target, n))
wl.EDITOR_DATA = EDITOR
wl.LIVE_DATA = os.path.join(S, "no-live")
wl.LAYER = os.path.join(S, "layer")
wl.LAYER_OBJ = os.path.join(wl.LAYER, "objects")
wl.LAYER_TEX = os.path.join(wl.LAYER, "textures")
wl.LAYER_WORLD = os.path.join(wl.LAYER, "world")
wl.APPLIED = os.path.join(wl.LAYER, "routes-applied.bin")
wl.ORIGINAL = os.path.join(wl.LAYER, "routes-original.bin")
wl.BACKUPS = os.path.join(S, "backups")

ok = []


def check(label, good):
    ok.append(bool(good))
    print(f"  {'OK ' if good else 'BAD'} {label}")


ed = wl.payload_map(EDITOR, "Textures")
st = wl.payload_map(wl.STOCK_DATA, "Textures")
custom = wl.custom_pictures(ed, st)
print("imported pictures in the editor:", custom)
check("the editor holds an imported model's picture", any("Imported~" in n for n in custom))
new, st_tex, surf, src, dst = wl.ground_plan(target)
check("an Apply would bring every imported picture", all(n in new for n in custom))
wl.apply_ground(target, new, st_tex, surf, src, dst)
game = wl.payload_map(target, "Textures")
check("the game's Textures.pak now holds them, byte for byte", all(game.get(n) == ed[n] for n in custom))
check("every shipped picture other than the two ground ones is as shipped", all(game[n] == st[n] for n in st if n not in wl.PICTURES))
check("their layer files exist", all(os.path.exists(os.path.join(wl.LAYER_TEX, os.path.basename(n))) for n in custom))
new2, *_ = wl.ground_plan(target)
check("a second Apply has nothing more for them", not any(n in new2 for n in custom))
wl.restore_pictures(target)
back = wl.payload_map(target, "Textures")
check("Restore: the game's Textures.pak is the factory's again, every name and byte", back == st)
check("Restore: the imported pictures' layer files are gone", not any(os.path.exists(os.path.join(wl.LAYER_TEX, os.path.basename(n))) for n in custom))
print(f"{sum(ok)}/{len(ok)}")
shutil.rmtree(S)
