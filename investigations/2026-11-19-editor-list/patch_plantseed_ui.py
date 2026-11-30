r"""patch_plantseed_ui.py (2026-11-20): the `plantseed` extra's panel row (World Editor box), tidy check, World Editor exe
(viewerpatch .crvw BASE+0x3040) and checkall entry. Every file: backup next to this script, temp file, py_compile, os.replace."""
import os
import py_compile
import shutil
import sys

W = r"D:\Projects Overflow\City Racing Work"
HERE = os.path.dirname(os.path.abspath(__file__))
SLOW = "--slow" in sys.argv


def edit(rel, pairs):
    path = os.path.join(W, rel)
    s = open(path, encoding="utf-8").read()
    if "plantseed" in s:
        print(f"{rel}: already has plantseed, skipped")
        return
    for a, b in pairs:
        assert s.count(a) == 1, (rel, s.count(a), a[:80])
        s = s.replace(a, b)
    shutil.copy2(path, os.path.join(HERE, os.path.basename(rel) + ".before-plantseed"))
    tmp = path + ".tmp"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    os.replace(tmp, path)
    print(f"{rel}: patched")


edit("crpanel.py", [
    ('''    "objup": ("Object roll", ''',
     '''    "plantseed": ("Rocks + trees keep their look", "A generated rock or tree keeps its look when others near it change.",
                  "The game makes most of its rocks and trees itself, from the ground map, and picks each one's model (that "
                  "is its colour) and tilt with random numbers. Those numbers ran on from one rock or tree to the next, so "
                  "taking, planting or removing one in the World Editor gave every later rock and tree of that 120 m "
                  "square a different look - a rock next to it could turn from purple to yellow.\\n\\n"
                  "Now each rock and tree picks its look from its own spot on the map only, so changing one never changes "
                  "another. Where things grow stays exactly the same, and grass is not touched (checked on the game's own "
                  "planting code).\\n\\n"
                  "Once, when you switch this on, every generated rock and tree gets a new random look (same places). Tree "
                  "crowns can still shuffle a little when a square is rebuilt."),
    "objup": ("Object roll", '''),
    ('''("linkpath", "keeplinks", "objup", "natureobj", "tallland")''',
     '''("linkpath", "keeplinks", "objup", "natureobj", "plantseed", "tallland")'''),
])
edit("panelcheck_tidy.py", [
    ('''["keeplinks", "linkpath", "natureobj", "objup", "tallland"]''',
     '''["keeplinks", "linkpath", "natureobj", "objup", "plantseed", "tallland"]'''),
])
edit(os.path.join("re-tools", "viewerpatch.py"), [
    ('''            "tallland", "linkpath", "objup", "natureobj"]
# 2026-11-19 natureobj: rocks + trees that are objects (the editor's 'take a generated plant') are drawn
''', '''            "tallland", "linkpath", "objup", "natureobj", "plantseed"]
# 2026-11-19 natureobj: rocks + trees that are objects (the editor's 'take a generated plant') are drawn
# 2026-11-20 plantseed: a generated rock / tree takes its look from its own cell (taking one no longer re-rolls the others)
'''),
    ('''             "natureobj": BASE + 0x3000}   # 0x100, 0x700, 0x200, 0x40''',
     '''             "natureobj": BASE + 0x3000, "plantseed": BASE + 0x3040}   # 0x100, 0x700, 0x200, 0x40, 0x80'''),
    ('''    and VIEW_CAVE["natureobj"] + 0x40 <= BASE + SIZE''',
     '''    and VIEW_CAVE["natureobj"] + 0x40 <= VIEW_CAVE["plantseed"] and VIEW_CAVE["plantseed"] + 0x80 <= BASE + SIZE'''),
    ('''"objup": 0x200, "natureobj": 0x40}[name]''', '''"objup": 0x200, "natureobj": 0x40, "plantseed": 0x80}[name]'''),
])
edit("checkall.py", [
    ('''    ("tall land: collision, heights, view box (tallland)", ["tallcheck.py"], True),
''', f'''    ("tall land: collision, heights, view box (tallland)", ["tallcheck.py"], True),
    ("rocks + trees keep their look: the real planting code (plantseed)", ["plantseedcheck.py"], {SLOW}),
'''),
])
