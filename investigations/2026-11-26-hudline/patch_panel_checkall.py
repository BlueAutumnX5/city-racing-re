r"""patch_panel_checkall.py - 2026-11-26 rechud: the panel box (Miscellaneous > For Claude (debugging)) and the
rechudcheck.py entry in checkall. Atomic per file: backup once -> temp -> py_compile -> child test-import -> os.replace.
"""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-26-hudline")


def patch(name, subs, probe):
    src = os.path.join(ROOT, name)
    s = open(src, encoding="utf-8").read()
    assert "rechud" not in s, f"{name} already patched"
    bak = os.path.join(INV, name.replace(".py", "_before_rechud.py"))
    if not os.path.exists(bak):
        shutil.copy2(src, bak)
    for old, new in subs:
        assert s.count(old) == 1, (name, old[:70])
        s = s.replace(old, new)
    tmp = src + ".rechud.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(name, "->", r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit(f"child import FAILED - {name} untouched")
    os.replace(tmp, src)
    print(name, "patched; backup", bak)


patch("crpanel.py", [
    ('''                 "any time. Nothing shows on screen. Turn it off when you do not need it."),
}''', '''                 "any time. Nothing shows on screen (unless you also tick 'last event on screen'). Turn it off when "
                 "you do not need it."),
    "rechud": ("Debug recorder: last event on screen", "Show the recorder's newest line under the top-left stats.",
               "One small yellow line under the top-left stats, in the same font: the newest thing the debug recorder "
               "wrote - police (blame, chase, caught), racer and traffic decisions, your F9 marks. It changes often.\\n\\n"
               "It needs the debug recorder and the top-left stats (they tick themselves), and it hides with the stats "
               "when you press G. It shows in screen recordings, so untick it for YouTube videos - the log keeps "
               "recording either way."),
}'''),
    ('''        ("For Claude (debugging)", ("recorder",)))),''',
     '''        ("For Claude (debugging)", ("recorder", "rechud")))),'''),
], "print('EXTRA', m.EXTRA['rechud'][0])")

patch("checkall.py", [
    ('''    ("debug recorder on real Windows: the log, F9, EXIT, off = no file (recorder)", ["recordercheck.py"], False),
''', '''    ("debug recorder on real Windows: the log, F9, EXIT, off = no file (recorder)", ["recordercheck.py"], False),
    ("recorder's on-screen line: the overlay's end door (rechud)", ["rechudcheck.py"], False),
'''),
], "print('entries', sum(1 for c in m.CHECKS if 'rechud' in c[1][0]))")
