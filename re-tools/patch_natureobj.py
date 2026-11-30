r"""patch_natureobj.py - the `natureobj` extra (2026-11-19): rocks and trees that are OBJECTS are drawn. racemod.py,
crpanel.py and re-tools/viewerpatch.py (the Editor exe gets the very same code), each ATOMICALLY (temp, compile,
os.replace). Run once; refuses if already applied."""
import os
import py_compile
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def edit(rel, pairs, marker):
    path = os.path.join(HERE, rel)
    s = open(path, encoding="utf-8").read()
    if marker in s:
        sys.exit(f"{rel}: already applied")
    for a, b in pairs:
        assert s.count(a) == 1, (rel, s.count(a), a[:90])
        s = s.replace(a, b)
    tmp = path + ".new"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(s)
    py_compile.compile(tmp, doraise=True)
    os.replace(tmp, path)
    print(f"{rel}: natureobj added")


edit("racemod.py", [
    ('''RELOCATABLE = {"tallland": tallland_patches, "linkpath": linkpath_patches, "objup": objup_patches}''',
     '''# ---- natureobj: rocks and trees that are OBJECTS are drawn (player 2026-11-19: a generated rock taken into the object
# list by the World Editor "is turning James Bond now (Invisible). Trees too"). The game draws its generated plants
# through the plant field (0x0263f328, batched); the static-object manager 0x026b1aa0 draws in two passes by type mask -
# 0x00421746 push 0x180 (bridges, buildings), 0x004217c8 push 0x600 (decor, lamp posts) - so a STONE (0x20) or TREE
# (0x40) object is never offered, and its draw branch (0x00410bd0 case 0) also skips it while its alpha +0x86c is 0,
# which only the plant field ever sets. Fix: the late pass takes 0x660, and the manager's draw loop (0x00453ebb
# `push 0; call 0x00452570`) gives a stone / tree object alpha 1 before drawing it. Generated plants never pass there.
NO_CAVE = HL_VA + 0x1D600                        # .. +0x1D640 (free: between the bird-view arrow's BA_T and HK_CAVE)
NO_MASK_SITE = 0x004217C8
NO_DRAW_SITE = 0x00453EBB


def natureobj_patches(base):
    cave = _s2asm(f"""
        test dword ptr [ecx+0x9d0], 0x60
        jz no_draw
        mov dword ptr [ecx+0x86c], 0x3f800000
    no_draw:
        push 0
        call 0x00452570
        jmp 0x00453ec2
    """, base, base + 0x40)
    return [
        (NO_MASK_SITE, bytes.fromhex("6800060000"), bytes.fromhex("6860060000"),
         "rocks + trees as objects: the late static-object pass also takes STONE / TREE objects (mask 0x600 -> 0x660)"),
        (NO_DRAW_SITE, bytes.fromhex("6a00e8aee6ffff"), _s2jmp(NO_DRAW_SITE, base, 7),
         "rocks + trees as objects: the manager's draw loop gives them alpha 1"),
        (base, bytes(len(cave)), cave, f"rocks + trees as objects cave ({len(cave)} bytes)"),
    ]


PATCHES["natureobj"] = natureobj_patches(NO_CAVE)

RELOCATABLE = {"tallland": tallland_patches, "linkpath": linkpath_patches, "objup": objup_patches,
               "natureobj": natureobj_patches}'''),
    ('''"keeplinks", "tallland", "linkpath", "objup")''', '''"keeplinks", "tallland", "linkpath", "objup", "natureobj")'''),
    ('''"objup": ["hlsect"],''', '''"objup": ["hlsect"], "natureobj": ["hlsect"],'''),
], "def natureobj_patches(")

edit("crpanel.py", [
    ('''    "objup": ("Object roll", ''', '''    "natureobj": ("Rocks + trees as objects", "Rocks and trees you took or placed in the World Editor are drawn.",
                  "The game makes most of its rocks and trees itself, from the ground map, and draws them its own way. "
                  "When the World Editor takes one of them (click it in Objects) or places a new one, it becomes a "
                  "normal object - and the original game never draws a rock or tree object: it stays invisible "
                  "(you can still bump into it).\\n\\n"
                  "With this, rock and tree objects are drawn like the generated ones. Nothing else changes."),
    "objup": ("Object roll", '''),
    ('''("linkpath", "keeplinks", "objup", "tallland")''', '''("linkpath", "keeplinks", "objup", "natureobj", "tallland")'''),
], '"natureobj":')

edit(os.path.join("re-tools", "viewerpatch.py"), [
    ('''            "tallland", "linkpath", "objup"]
VIEW_CAVE = {"tallland": BASE + 0x2400, "linkpath": BASE + 0x2600, "objup": BASE + 0x2E00}   # 0x100, 0x700, 0x200
assert KEEP + 0x100 <= VIEW_CAVE["tallland"] and VIEW_CAVE["tallland"] + 0x100 <= VIEW_CAVE["linkpath"] \\
    and VIEW_CAVE["linkpath"] + 0x700 <= VIEW_CAVE["objup"] and VIEW_CAVE["objup"] + 0x200 <= BASE + SIZE''',
     '''            "tallland", "linkpath", "objup", "natureobj"]
# 2026-11-19 natureobj: rocks + trees that are objects (the editor's 'take a generated plant') are drawn
VIEW_CAVE = {"tallland": BASE + 0x2400, "linkpath": BASE + 0x2600, "objup": BASE + 0x2E00,
             "natureobj": BASE + 0x3000}   # 0x100, 0x700, 0x200, 0x40
assert KEEP + 0x100 <= VIEW_CAVE["tallland"] and VIEW_CAVE["tallland"] + 0x100 <= VIEW_CAVE["linkpath"] \\
    and VIEW_CAVE["linkpath"] + 0x700 <= VIEW_CAVE["objup"] and VIEW_CAVE["objup"] + 0x200 <= VIEW_CAVE["natureobj"] \\
    and VIEW_CAVE["natureobj"] + 0x40 <= BASE + SIZE'''),
    ('''                "tallland": 0x100, "linkpath": 0x700, "objup": 0x200}[name], (name, hex(va_))''',
     '''                "tallland": 0x100, "linkpath": 0x700, "objup": 0x200, "natureobj": 0x40}[name], (name, hex(va_))'''),
], '"natureobj"')
