r"""patch_trail_ui.py (2026-11-20): the linger extra's panel text (engine smoke trail at speed, the player's darkness)
and its checkall label. Atomic per file; each temp file must IMPORT before it replaces the original."""
import os
import py_compile
import shutil
import subprocess
import sys

W = r"D:\Projects Overflow\City Racing Work"
HERE = os.path.dirname(os.path.abspath(__file__))


def edit(rel, a, b):
    path = os.path.join(W, rel)
    s = open(path, encoding="utf-8").read()
    if b in s:
        print(f"{rel}: already done")
        return
    assert s.count(a) == 1, (rel, s.count(a))
    s = s.replace(a, b)
    shutil.copy2(path, os.path.join(HERE, os.path.basename(rel) + ".before-trail"))
    tmp = path + ".tmp"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    chk = subprocess.run([sys.executable, "-c",
                          "import importlib.util as u, importlib.machinery as mc, sys; "
                          f"sys.path.insert(0, r'{W}'); "
                          f"ld = mc.SourceFileLoader('try_mod', r'{tmp}'); sp = u.spec_from_loader('try_mod', ld); "
                          "m = u.module_from_spec(sp); ld.exec_module(m); print('imports OK')"],
                         capture_output=True, text=True, cwd=W)
    assert chk.returncode == 0 and "imports OK" in chk.stdout, chk.stderr[-800:]
    os.replace(tmp, path)
    print(f"{rel}: patched")


edit("crpanel.py",
     '''               "- Smoke from a damaged engine (the game: 0.5-1.25 s), as a thin trail: a third as many puffs, "
               "rising and growing slower, so a wreck trails a dark plume about 5 m tall instead of a tower. A "
               "half-damaged engine smokes as darkly as in the original game.\\n\\n"''',
     '''               "- Smoke from a damaged engine (the game: 0.5-1.25 s), as a thin trail: standing still, a third "
               "as many puffs, rising and growing slower, so a wreck trails a dark plume about 5 m tall instead of a "
               "tower. On the move a puff comes at least every metre (at most 20 a second), born wide enough to "
               "touch the last one, so a fast damaged car pulls one joined trail instead of separate black blobs. "
               "It gets darker with the damage: as in the original game up to half damage, 0.30 at 60 %, 0.35 at "
               "100 %.\\n\\n"''')
edit("checkall.py",
     '''    ("damaged-engine smoke 6 s (linger)", ["enginesmokecheck.py"], False),''',
     '''    ("damaged-engine smoke: 6 s, joined trail at speed (linger)", ["enginesmokecheck.py"], False),''')
