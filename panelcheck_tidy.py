r"""panelcheck_tidy.py - the control panel after the 2026-11-12 tidy, built OFF-SCREEN (withdrawn, never shown).

Checks: the themed tabs in order; every extra in racemod.EXTRAS has exactly one row; every box is A-Z by the shown
name; no 'Other extras' box; the World Editor rows sit in their own box; the Start buttons exist and the World Editor
button no longer opens a .bat; the saved settings load unchanged (nothing is written); the window fits the screen.
Exits 0 when all pass."""
import os
import sys
import tkinter.ttk as ttk

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import crpanel
import racemod

OK = []


def check(label, cond, extra=""):
    OK.append(bool(cond))
    print(("  PASS  " if cond else "  FAIL  ") + label + (("  " + str(extra)) if extra else ""), flush=True)


_styles = crpanel.Panel._styles


def hidden_styles(self):
    self.withdraw()
    _styles(self)


crpanel.Panel._styles = hidden_styles
state_file = getattr(racemod, "STATE", None)
state_before = open(state_file, "rb").read() if state_file and os.path.exists(state_file) else None
app = crpanel.Panel()
app.update_idletasks()
check("Panel() built off-screen (withdrawn)", app.state() == "withdrawn", app.state())

tabs = [app.nb.tab(t, "text").strip() for t in app.nb.tabs()]
want = [t for t, _ in crpanel.TABS] + ["What it looks like"]
check("tabs in order", tabs == want, tabs)


def walk(w):
    yield w
    for c in w.winfo_children():
        yield from walk(c)


boxes = [w for w in walk(app) if isinstance(w, ttk.LabelFrame)]
rows = {}
for b in boxes:
    names = [n for n, cb in app.cbs.items() if cb.master is b]
    if names:
        names.sort(key=lambda n: int(app.cbs[n].grid_info()["row"]))
        rows[b.cget("text")] = names
for box, names in rows.items():
    shown = [crpanel.EXTRA[n][0] for n in names]
    check(f"A-Z: {box[:40]}", shown == sorted(shown, key=lambda s: s.lower().replace("'", "")), shown)
every = [n for ns in rows.values() for n in ns]
check("every extra has exactly one row", sorted(every) == sorted(racemod.EXTRAS) and len(every) == len(set(every)),
      sorted(set(racemod.EXTRAS) ^ set(every)))
check("no 'Other extras' box (every extra is on a themed tab)", "Other extras" not in rows)
we = [b for b in rows if b.startswith("For World Editor maps")]
check("World Editor rows in their own box", we and sorted(rows[we[0]]) == ["keeplinks", "linkpath", "natureobj", "objup", "plantseed", "tallland"],
      rows.get(we[0]) if we else None)
check("Gearbox power renamed next to Manual gearbox", crpanel.EXTRA["manpower"][0] == "Manual gearbox power")

btns = {w.cget("text"): w for w in walk(app) if isinstance(w, ttk.Button)}
check("buttons 'Start the game' and 'Start World Editor'", "Start the game" in btns and "Start World Editor" in btns)
check("no 'Open World Editor' (.bat) button left", "Open World Editor" not in btns)
check("editor exe path exists", os.path.exists(crpanel.EDITOR_EXE), crpanel.EDITOR_EXE)
check("game_running(path) works for both copies", isinstance(crpanel.game_running(), bool)
      and isinstance(crpanel.game_running(crpanel.EDITOR_EXE), bool),
      (crpanel.game_running(), crpanel.game_running(crpanel.EDITOR_EXE)))

sv = app.saved()
c0 = app.config(dry=True)
# + the default-on extras an Apply never saw (2026-11-28: crpanel.DEFAULT_ON, racemod's known_extras) - ticked on
# purpose, they show as "changed, not applied yet"; every other difference is still a failure
fresh = {n for n in getattr(crpanel, "DEFAULT_ON", ()) if n not in sv.get("known", []) and n not in sv["extras"]}
check("saved settings load unchanged: config() == saved extras (+ new default-on extras)",
      set(c0["extras"]) == set(sv["extras"]) | fresh, sorted(set(c0["extras"]) ^ (set(sv["extras"]) | fresh)))
check("a new default-on extra is ticked once (hairpins, until an Apply has seen it)",
      ("hairpins" in c0["extras"]) == ("hairpins" in sv["extras"] or "hairpins" not in sv.get("known", [])),
      (sorted(fresh), "known_extras saved" if sv.get("known") else "no known_extras yet"))
app._fit_screen()
app.update_idletasks()
sw, sh = app.winfo_screenwidth(), app.winfo_screenheight()
check("window fits the screen", app.winfo_reqwidth() <= sw and app.winfo_reqheight() <= sh - 40,
      f"{app.winfo_reqwidth()}x{app.winfo_reqheight()} on {sw}x{sh}")
tw = sum(app.nb.tk.call("font", "measure", "TkDefaultFont", app.nb.tab(t, "text")) + 12 for t in app.nb.tabs())
check("tab row fits the window width", tw < app.winfo_reqwidth(), f"tabs ~{tw}px, window {app.winfo_reqwidth()}px")
app.destroy()
after = open(state_file, "rb").read() if state_file and os.path.exists(state_file) else None
check("state file untouched", after == state_before)
print(f"{sum(OK)}/{len(OK)} passed")
sys.exit(0 if all(OK) else 1)
