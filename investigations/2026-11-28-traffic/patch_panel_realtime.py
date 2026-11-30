r"""patch_panel_realtime.py - 2026-11-28 (player: "make the repair button, put a new Tab 'Real-Time', put the button in
there. We put things that can be do in Real-Time in this tab"): crpanel.py gets the Real-Time tab (realtime.py) with
"Repair my car" + a live status line. Atomic: backup once -> temp -> py_compile -> child test-import -> os.replace."""
import os
import py_compile
import shutil
import subprocess
import sys

ROOT = r"D:\Projects Overflow\City Racing Work"
INV = os.path.join(ROOT, "investigations", "2026-11-28-traffic")
SRC = os.path.join(ROOT, "crpanel.py")

SUBS = [
    # import
    ('''import racemod   # noqa: E402
''', '''import racemod   # noqa: E402
import realtime  # noqa: E402  (the Real-Time tab: things done live in the running game)
'''),
    # the tab (last of the themed tabs, before "What it looks like")
    ('''        ("For Claude (debugging)", ("recorder", "rechud")))),
)
''', '''        ("For Claude (debugging)", ("recorder", "rechud")))),
    ("Real-Time", ()),   # 2026-11-28 player: things done LIVE while the game runs, no Apply (realtime.py)
)
'''),
    # build it; no "every extra is OFF" note on it
    ('''        for title in (t for t, _b in TABS if t != "Lighting"):''',
     '''        self._build_realtime(pages["Real-Time"])
        for title in (t for t, _b in TABS if t not in ("Lighting", "Real-Time")):'''),
    # the status line rides on the game watcher (every 2 s, read only)
    ('''    def _watch_game(self):
        while True:
            self.q.put(("game", game_running()))
            threading.Event().wait(2.0)
''', '''    def _watch_game(self):
        while True:
            self.q.put(("game", game_running()))
            try:
                self.q.put(("rt_status", realtime.status_line(racemod.GAME)))
            except Exception as e:      # never let the status line stop the game watcher
                self.q.put(("rt_status", f"(status unavailable: {e})"))
            threading.Event().wait(2.0)

    # ---------- the Real-Time tab (2026-11-28)
    def _build_realtime(self, page):
        pad = dict(padx=8, pady=3)
        ttk.Label(page, style="Small.TLabel", wraplength=900, justify="left",
                  text="Things that happen in the RUNNING game, right when you press them - no Apply, nothing saved, "
                       "game.exe is not changed. They only touch your own car, the way the game itself does it."
                  ).pack(fill="x", padx=12, pady=4)
        box = ttk.LabelFrame(page, text="Your car")
        box.pack(fill="x", **pad)
        self.rt_btn = ttk.Button(box, text="Repair my car", command=self._repair_car)
        self.rt_btn.grid(row=0, column=0, sticky="w", padx=6, pady=4)
        Tip(self.rt_btn, "Repairs your car completely, as the Workshop does - free, and it works in the middle of a "
                         "race.\\n\\n"
                         "The game itself does the repair (its own Workshop repair: a short shower of sparks, about "
                         "1 second): the dents come out of the body, the tyres and the engine are as new - a blown or "
                         "limping engine runs again - and the car gets its full power back.\\n\\n"
                         "Only while you are driving normally (not in a menu, not busted). Your steering and pedals "
                         "keep working during the sparks.")
        self.rt_status = ttk.Label(box, text="checking the game...")
        self.rt_status.grid(row=0, column=1, sticky="w", padx=12)
        Tip(self.rt_status, "Read from the running game every 2 seconds: your car's damage as the game counts it "
                            "(body, tyres and engine together; the Workshop's repair bill grows with it).")
        self.rt_log = ttk.Label(box, text="", style="Small.TLabel", wraplength=860, justify="left")
        self.rt_log.grid(row=1, column=0, columnspan=2, sticky="w", padx=6, pady=(0, 4))

    def _repair_car(self):
        if getattr(self, "_rt_busy", False):
            return
        self._rt_busy = True
        self.rt_btn.configure(state="disabled")
        self.rt_log.configure(text="Repairing...")

        def work():
            lines = []
            ok = False
            try:
                ok = realtime.repair_player(racemod.GAME, say=lines.append)
            except Exception as e:
                lines.append(f"Repair failed: {e}")
            self.q.put(("rt_done", (ok, " ".join(lines))))
        threading.Thread(target=work, daemon=True).start()
'''),
    # the pump
    ('''                elif kind == "done":
                    self._finished(*val)
''', '''                elif kind == "done":
                    self._finished(*val)
                elif kind == "rt_status":
                    if hasattr(self, "rt_status"):
                        self.rt_status.configure(text=val)
                elif kind == "rt_done":
                    self._rt_busy = False
                    self.rt_btn.configure(state="normal")
                    self.rt_log.configure(text=val[1])
                    self.say(f"[Real-Time] {val[1]}")
'''),
]


def main():
    s = open(SRC, encoding="utf-8").read()
    assert "_build_realtime" not in s, "already patched"
    bak = os.path.join(INV, "crpanel_before_realtime.py")
    if not os.path.exists(bak):
        shutil.copy2(SRC, bak)
    for old, new in SUBS:
        assert s.count(old) == 1, old[:80]
        s = s.replace(old, new)
    tmp = SRC + ".realtime.tmp.py"
    open(tmp, "w", encoding="utf-8").write(s)
    py_compile.compile(tmp, doraise=True)
    probe = ("print('tabs', [t for t, _ in m.TABS][-2:]); print('has build', hasattr(m.Panel, '_build_realtime'), "
             "hasattr(m.Panel, '_repair_car'))")
    r = subprocess.run([sys.executable, "-c", "import importlib.util,sys;sys.path.insert(0,r'%s');"
                        "sp=importlib.util.spec_from_file_location('t',r'%s');m=importlib.util.module_from_spec(sp);"
                        "sp.loader.exec_module(m);%s" % (ROOT, tmp, probe)], capture_output=True, text=True, cwd=ROOT)
    print(r.stdout.strip(), r.stderr[-1500:])
    if r.returncode != 0:
        os.remove(tmp)
        raise SystemExit("child import FAILED - crpanel.py untouched")
    os.replace(tmp, SRC)
    print("crpanel.py patched; backup", bak)


if __name__ == "__main__":
    main()
