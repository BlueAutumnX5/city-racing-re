r"""World edits, the way from the World Editor's own copy into the City Racing RE install.

  status            what an Apply would do (changes nothing)
  apply             bring the Editor copy's routes, object lists, ground pictures + surfaces into the game (game closed)
  restore           put the original world back - in the game AND in the World Editor copy (backups first)
  --target <Data>   work on another copy of the Data folder (tests)
  --editor <Data>   the Editor copy's Data folder to restore with it (tests; with --target and no --editor: none)

The Car Tuner and carmod rebuild Objects.pak from the factory backup on every Apply, so object edits live in a LAYER:
`World edits\objects\XX_ZZ.obj`, the changed StaticObjects.obj files. overlay() puts them on top of any rebuild, so
neither tool can lose the other's work. Everything else in Objects.pak (the car stats) is left as it is.

Routes keep their own history: `World edits\routes-applied.bin` is what the last Apply brought over, so only the cells the
editor changed since then are written, and lines drawn in the Map Editor meanwhile stay. The route files are the same size
for ever, so they are patched inside World.pak. A backup of everything touched goes to backups\world-apply-<time>.
"""

import datetime
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import crpak

HERE = os.path.dirname(os.path.abspath(__file__))
EDITOR_DATA = r"D:\Projects Overflow\City Racing Editor\Data"
STOCK_DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
LIVE_DATA = crpak.GAME_DATA
LAYER = os.path.join(HERE, "mods", "World edits")
LAYER_OBJ = os.path.join(LAYER, "objects")
APPLIED = os.path.join(LAYER, "routes-applied.bin")
ORIGINAL = os.path.join(LAYER, "routes-original.bin")
BACKUPS = os.path.join(HERE, "backups")
LAYER_TEX = os.path.join(LAYER, "textures")
LAYER_WORLD = os.path.join(LAYER, "world")
GONE = b"removed by the World Editor"          # a layer file with this text: the entry leaves the archive
SURFACE = "crsurface.dat"
PICTURES = ("Data/Landscape/LandscapeTex.jpg", "Data/Landscape/RoadsAlpha.jpg")
GR, WP = "Data/Landscape/GlobalRoute.dat", "Data/Landscape/WayPointsMap.dat"
CELLS, REC = 360000, 48
ROUTE_BYTES = CELLS * REC + CELLS


CUSTOM = "Data/Static/Bridges/Custom/"         # bridges and roads on water the editor made: their own mesh + description
CUSTOM_FILE = "bridge__"
SCALED = "Data/Static/Custom/"                 # scaled copies of models the object gizmo made (World Editor tool 4)
SCALED_FILE = "custom__"


def is_list(name):
    return name.lower().endswith("/staticobjects.obj")


def is_custom(name):
    n = name.lower()
    return n.startswith(CUSTOM.lower()) or n.startswith(SCALED.lower())


def is_ours(name):
    """what the object layer owns in Objects.pak"""
    return is_list(name) or is_custom(name)


def layer_file(name):
    if name.lower().startswith(SCALED.lower()):
        return os.path.join(LAYER_OBJ, SCALED_FILE + name.split("/")[-1])
    if is_custom(name):
        return os.path.join(LAYER_OBJ, CUSTOM_FILE + name.split("/")[-1])
    return os.path.join(LAYER_OBJ, name.split("/")[-2] + ".obj")


def layer_name(file):
    if file.startswith(SCALED_FILE):
        return SCALED + file[len(SCALED_FILE):]
    if file.startswith(CUSTOM_FILE):
        return CUSTOM + file[len(CUSTOM_FILE):]
    return f"Data/Landscape/{file[:-4]}/StaticObjects.obj"


def key(name):
    return name.lower()


def overlay(names, payloads):
    """the world layer on top of an Objects archive: changed lists replaced, new ones inserted where the index sorts them"""
    d = dict(zip(names, payloads))
    if os.path.isdir(LAYER_OBJ):
        for f in sorted(os.listdir(LAYER_OBJ)):
            with open(os.path.join(LAYER_OBJ, f), "rb") as h:
                d[layer_name(f)] = crpak.xor80(h.read())
    names = sorted(d, key=key)
    return names, [d[n] for n in names]


def payload_map(data_dir, arc):
    entries, _, payloads, _ = crpak.load_archive(data_dir, arc)
    return {n: p for (n, _, _), p in zip(entries, payloads)}


def changed_lists():
    """the Editor copy's lists that differ from the factory's: {name: plain text}"""
    ed, st = payload_map(EDITOR_DATA, "Objects"), payload_map(STOCK_DATA, "Objects")
    return {n: crpak.xor80(p) for n, p in ed.items() if is_ours(n) and st.get(n) != p}


def read_routes(data_dir):
    entries, _ = crpak.read_index(os.path.join(data_dir, "World.hdr"))
    idx = {n: (s, o) for n, s, o in entries}
    (gs, go), (ws, wo) = idx[GR], idx[WP]
    if gs != CELLS * REC or ws != CELLS:
        raise SystemExit("route files have an unexpected size")
    with open(os.path.join(data_dir, "World.pak"), "rb") as f:
        f.seek(go)
        a = f.read(gs)
        f.seek(wo)
        b = f.read(ws)
    return a + b, go, wo


def changed_cells(old, new):
    """cells whose route record or waypoint value differ"""
    out = []
    if old == new:
        return out
    for i in range(CELLS):
        o = i * REC
        if old[o:o + REC] != new[o:o + REC] or old[CELLS * REC + i] != new[CELLS * REC + i]:
            out.append(i)
    return out


def road_check(ed, cells):
    """the rule the game cannot survive without, and what races will not like.
    A line cell with more than 4 links overruns the record at load (racesim: wild reads on such maps; with at most 4, none in
    2,400 courses). An open end costs races: 40 dead ends took stock courses from 54 % to 17 %, chaos from 100 % to 18 %, joined
    roads none of that (chaos stays 100 %). A course that fails just gives no race at that board."""
    over, open_ends, seen = 0, 0, set()
    new = set(cells)
    for i in cells:
        r, c = i // 600, i % 600
        for y in range(max(r - 1, 0), min(r + 2, 600)):
            for x in range(max(c - 1, 0), min(c + 2, 600)):
                j = y * 600 + x
                k = ed[j * REC]
                if j in seen or k not in (3, 4):
                    continue
                seen.add(j)
                if not (0 < y < 599 and 0 < x < 599):
                    over += 1
                    continue
                if k == 3:
                    # traffic: its SAVED links (the game keeps them, racemod keeplinks); touching boxes may stay apart
                    n = ed[j * REC + 0x20]
                else:
                    # pavement: the game links touching cells at load
                    n = sum(1 for b in range(y - 1, y + 2) for a in range(x - 1, x + 2)
                            if (a, b) != (x, y) and ed[(b * 600 + a) * REC] == k)
                over += n > 4
                open_ends += k == 3 and n == 1 and j in new
    return over, open_ends


def game_running():
    r = subprocess.run(["tasklist", "/FI", "IMAGENAME eq game.exe"], capture_output=True, text=True, creationflags=0x08000000)
    return "game.exe" in r.stdout


def write_objects(data_dir, payload_of, arc="Objects"):
    """rebuild an archive pair: `payload_of` maps names to the payloads to install"""
    names = sorted(payload_of, key=key)
    hdr, pak = crpak.build_archive(names, [payload_of[n] for n in names])
    for ext, blob in (("hdr", hdr), ("pak", pak)):
        dst = os.path.join(data_dir, f"{arc}.{ext}")
        with open(dst + ".new", "wb") as f:
            f.write(blob)
        os.replace(dst + ".new", dst)
    e2, stored, _, blob = crpak.load_archive(data_dir, arc)
    if stored != len(e2) or e2[-1][1] + e2[-1][2] != len(blob):
        raise SystemExit(f"the rebuilt {arc} archive did not read back")


def is_world(name):
    """what the road tools change in World.pak"""
    n = name.lower()
    return n.endswith(("/roads.msh", "/roadssectoring.msh", "/sidewalks.msh")) or is_custom(n) or n in (
        "data/landscape/altitudemap.dat", "data/landscape/staticobjectsplacemap.dat")


def world_file(name):
    return os.path.join(LAYER_WORLD, name.replace("/", "__"))


def world_name(file):
    return file.replace("__", "/")


def world_plan():
    """road meshes + ground: {name: payload or None} differing from the factory, and what changed since the last Apply"""
    os.makedirs(LAYER_WORLD, exist_ok=True)
    ed, st = payload_map(EDITOR_DATA, "World"), payload_map(STOCK_DATA, "World")
    now = {}
    for n in set(ed) | set(st):
        if is_world(n) and ed.get(n) != st.get(n):
            now[n] = ed.get(n)
    known = {world_name(f) for f in os.listdir(LAYER_WORLD)}
    fresh = []
    for n, p in now.items():
        have = open(world_file(n), "rb").read() if n in known else None
        if have != (p if p is not None else GONE):
            fresh.append(n)
    return now, fresh, sorted(known - set(now)), st


def apply_world(data_dir, now, fresh, back, st):
    for n in fresh:
        with open(world_file(n), "wb") as f:
            f.write(now[n] if now[n] is not None else GONE)
    for n in back:
        os.remove(world_file(n))
    cur = payload_map(data_dir, "World")
    for n in back:
        if n in st:
            cur[n] = st[n]
        else:
            cur.pop(n, None)
    for n in fresh:
        if now[n] is None:
            cur.pop(n, None)
        else:
            cur[n] = now[n]
    write_objects(data_dir, cur, "World")
    print(f"roads + ground: {len(fresh)} files in the game, {len(back)} back to factory")


def custom_pictures(ed, st):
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
            new[n] = ed[n]
    src = os.path.join(os.path.dirname(EDITOR_DATA), SURFACE)
    dst = os.path.join(os.path.dirname(data_dir), SURFACE)
    surf = os.path.exists(src) and (not os.path.exists(dst) or open(src, "rb").read() != open(dst, "rb").read())
    return new, st, surf, src, dst


def apply_ground(data_dir, new, st, surf, src, dst):
    if new:
        cur = payload_map(data_dir, "Textures")
        for n, p in new.items():
            have = os.path.join(LAYER_TEX, os.path.basename(n))
            if p == st.get(n):
                if os.path.exists(have):
                    os.remove(have)
            else:
                with open(have, "wb") as f:
                    f.write(p)
            cur[n] = p
        write_objects(data_dir, cur, "Textures")
        print(f"ground: {len(new)} pictures in the game")
    if surf:
        shutil.copy2(src, dst)
        print("ground: surfaces and their grip in the game (they need the Painted surfaces extra on)")


def backup(data_dir, routes):
    d = os.path.join(BACKUPS, "world-apply-" + datetime.datetime.now().strftime("%Y-%m-%d_%H%M%S_%f"))
    os.makedirs(d)
    for n in ("Objects.hdr", "Objects.pak", "Textures.hdr", "Textures.pak", "World.hdr", "World.pak"):
        shutil.copy2(os.path.join(data_dir, n), os.path.join(d, n))
    with open(os.path.join(d, "routes.bin"), "wb") as f:
        f.write(routes)
    return d


def first_time(live_routes):
    """the very first run: what the game has now is the original world"""
    os.makedirs(LAYER_OBJ, exist_ok=True)
    if not os.path.exists(ORIGINAL):
        with open(ORIGINAL, "wb") as f:
            f.write(live_routes)
    if not os.path.exists(APPLIED):
        with open(APPLIED, "wb") as f:
            f.write(live_routes)


def write_cells(data_dir, cells, source, go, wo):
    with open(os.path.join(data_dir, "World.pak"), "r+b") as f:
        for i in cells:
            f.seek(go + i * REC)
            f.write(source[i * REC:(i + 1) * REC])
            f.seek(wo + i)
            f.write(source[CELLS * REC + i:CELLS * REC + i + 1])


def plan(data_dir):
    live, go, wo = read_routes(data_dir)
    first_time(live)
    ed, _, _ = read_routes(EDITOR_DATA)
    was = open(APPLIED, "rb").read()
    lists = changed_lists()
    known = {layer_name(f) for f in os.listdir(LAYER_OBJ)}
    add = [n for n, t in lists.items() if n not in known or open(layer_file(n), "rb").read() != t]
    drop = sorted(known - set(lists))
    return live, go, wo, ed, changed_cells(was, ed), lists, add, drop


def describe(cells, lists, add, drop, ed):
    print(f"routes: {len(cells):,} cells changed in the editor since the last Apply")
    over, ends = road_check(ed, cells)
    if over:
        print(f"REFUSED: {over} road cells have too many links or touch the map edge, the game would crash on them")
    if ends:
        print(f"note: {ends} traffic road ends are not joined to anything. Races that run into one are not created: join both ends for races")
    print(f"objects: {len(lists)} map parts differ from the factory map, {len(add)} new or changed since the last Apply, {len(drop)} back to factory")


def cmd_status(data_dir):
    _, _, _, ed, cells, lists, add, drop = plan(data_dir)
    describe(cells, lists, add, drop, ed)
    new, _, surf, _, _ = ground_plan(data_dir)
    print(f"ground: {len(new)} pictures changed, surfaces {'changed' if surf else 'the same'}")
    _, fresh, back, _ = world_plan()
    print(f"roads + ground shape: {len(fresh)} files new or changed, {len(back)} back to factory")
    print("nothing to apply" if not (cells or add or drop or new or surf or fresh or back) else "ready to apply")
    return 0


KEEPLINKS_AT, KEEPLINKS_STOCK = 0x0042BE3F, bytes.fromhex("8d72ff8d4a01")


def keeps_links(data_dir):
    """does this game's exe keep the saved AI traffic links (racemod `keeplinks`)? None = no exe there (tests)"""
    exe = os.path.join(os.path.dirname(data_dir), "game.exe")
    if not os.path.exists(exe):
        return None
    d = open(exe, "rb").read()
    pe = struct.unpack_from("<I", d, 0x3C)[0]
    n, opt = struct.unpack_from("<H", d, pe + 6)[0], struct.unpack_from("<H", d, pe + 20)[0]
    for k in range(n):
        o = pe + 24 + opt + 40 * k
        vs, va, rs, ro = struct.unpack_from("<IIII", d, o + 8)
        if va <= KEEPLINKS_AT - 0x400000 < va + rs:
            at = ro + KEEPLINKS_AT - 0x400000 - va
            return d[at:at + 6] != KEEPLINKS_STOCK
    return False


def cmd_apply(data_dir):
    if data_dir == LIVE_DATA and game_running():
        print("The game or the World Editor is running: close it first.")
        return 1
    live, go, wo, ed, cells, lists, add, drop = plan(data_dir)
    describe(cells, lists, add, drop, ed)
    if cells and keeps_links(data_dir) is False:
        print("REFUSED: this game still links every touching red box by itself at load, so your AI links would be lost "
              "(and a crowded spot could crash it). Tick 'Keep my AI links' in RE Control Panel, press Apply there first, "
              "then apply the world edits.")
        return 1
    if road_check(ed, cells)[0]:
        return 1
    new, st_tex, surf, src, dst = ground_plan(data_dir)
    now, fresh, back, st_world = world_plan()
    if not (cells or add or drop or new or surf or fresh or back):
        print("nothing to apply")
        return 0
    b = backup(data_dir, live)
    print("backup:", b)
    apply_ground(data_dir, new, st_tex, surf, src, dst)
    if fresh or back:
        apply_world(data_dir, now, fresh, back, st_world)
    _, go, wo = read_routes(data_dir)          # the rebuild may have moved them
    write_cells(data_dir, cells, ed, go, wo)
    for n in drop:
        os.remove(layer_file(n))
    for n in add:
        with open(layer_file(n), "wb") as f:
            f.write(lists[n])
    st, cur = payload_map(STOCK_DATA, "Objects"), payload_map(data_dir, "Objects")
    # anything not in the layer goes back to the factory's list, what is in the layer goes on top; the rest (cars) stays
    for n in list(cur):
        if is_ours(n):
            if n in st:
                cur[n] = st[n]
            else:
                del cur[n]
    names, pl = overlay(list(cur), [cur[n] for n in cur])
    write_objects(data_dir, dict(zip(names, pl)))
    with open(APPLIED, "wb") as f:
        f.write(ed)
    verify(data_dir, ed, cells)
    print("DONE: world edits are in the game")
    return 0


def verify(data_dir, ed, cells):
    now, _, _ = read_routes(data_dir)
    bad = sum(1 for i in cells if now[i * REC:(i + 1) * REC] != ed[i * REC:(i + 1) * REC] or now[CELLS * REC + i] != ed[CELLS * REC + i])
    arc = payload_map(data_dir, "Objects")
    wrong = 0
    for f in os.listdir(LAYER_OBJ):
        if crpak.xor80(arc.get(layer_name(f), b"")) != open(os.path.join(LAYER_OBJ, f), "rb").read():
            wrong += 1
    if bad or wrong:
        raise SystemExit(f"NOT RIGHT after writing: {bad} route cells, {wrong} object lists differ")
    print(f"checked: {len(cells):,} route cells and {len(os.listdir(LAYER_OBJ))} object lists read back right")


ARCHIVES = ("Objects.hdr", "Objects.pak", "Textures.hdr", "Textures.pak", "World.hdr", "World.pak")


def restore_editor(data_dir, editor_dir):
    """the Editor copy's world = the game's (original) world again; its own archives backed up first"""
    if not editor_dir or not os.path.isdir(editor_dir):
        return
    b = os.path.join(BACKUPS, "editor-restore-" + datetime.datetime.now().strftime("%Y-%m-%d_%H%M%S_%f"))
    os.makedirs(b)
    for n in ARCHIVES:
        shutil.copy2(os.path.join(editor_dir, n), os.path.join(b, n))
    surface = os.path.join(os.path.dirname(editor_dir), SURFACE)
    if os.path.exists(surface):
        shutil.copy2(surface, os.path.join(b, SURFACE))
    print("World Editor backup:", b)
    for n in ARCHIVES:
        shutil.copy2(os.path.join(data_dir, n), os.path.join(editor_dir, n))
    if os.path.exists(surface):
        os.remove(surface)
    same = all(sha_file(os.path.join(data_dir, n)) == sha_file(os.path.join(editor_dir, n)) for n in ARCHIVES)
    print(f"World Editor copy: its world is the original again ({'verified' if same else 'NOT RIGHT'})")


def sha_file(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for blk in iter(lambda: f.read(1 << 20), b""):
            h.update(blk)
    return h.hexdigest()


def restore_pictures(data_dir):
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


def cmd_restore(data_dir, editor_dir=EDITOR_DATA):
    if data_dir == LIVE_DATA and game_running():
        print("The game or the World Editor is running: close it first.")
        return 1
    live, go, wo = read_routes(data_dir)
    if not os.path.exists(ORIGINAL):
        print("nothing has ever been applied: the game's world is the original")
        restore_editor(data_dir, editor_dir)
        print("DONE: original world in the game and the World Editor.")
        return 0
    orig = open(ORIGINAL, "rb").read()
    b = backup(data_dir, live)
    print("backup:", b)
    if os.path.isdir(LAYER_WORLD) and os.listdir(LAYER_WORLD):
        apply_world(data_dir, {}, [], sorted(world_name(f) for f in os.listdir(LAYER_WORLD)), payload_map(STOCK_DATA, "World"))
        live, go, wo = read_routes(data_dir)
    cells = changed_cells(live, orig)
    write_cells(data_dir, cells, orig, go, wo)
    for f in os.listdir(LAYER_OBJ):
        os.remove(os.path.join(LAYER_OBJ, f))
    st, cur = payload_map(STOCK_DATA, "Objects"), payload_map(data_dir, "Objects")
    for n in list(cur):
        if is_ours(n):
            if n in st:
                cur[n] = st[n]
            else:
                del cur[n]
    write_objects(data_dir, cur)
    restore_pictures(data_dir)
    surface = os.path.join(os.path.dirname(data_dir), SURFACE)
    if os.path.exists(surface):
        os.remove(surface)
    with open(APPLIED, "wb") as f:
        f.write(orig)
    restore_editor(data_dir, editor_dir)
    print(f"DONE: original world back in the game and the World Editor ({len(cells):,} route cells, all object lists).")
    return 0


def main():
    a = sys.argv[1:]
    data = LIVE_DATA
    if "--target" in a:
        i = a.index("--target")
        data = a[i + 1]
        del a[i:i + 2]
    editor = EDITOR_DATA if data == LIVE_DATA else None
    if "--editor" in a:
        i = a.index("--editor")
        editor = a[i + 1]
        del a[i:i + 2]
    cmd = a[0] if a else "status"
    if cmd == "restore":
        return cmd_restore(data, editor)
    return {"status": cmd_status, "apply": cmd_apply}[cmd](data)


if __name__ == "__main__":
    sys.exit(main())
