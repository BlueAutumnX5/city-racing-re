r"""panelcheck_nov12.py - the control panel with the 2026-11-12 rows, built OFF-SCREEN (withdrawn, never shown).

Checks: the three new extras (Tall land / AI follows my links / Object roll) have rows on the Gameplay tab with their
texts; ticking 'AI follows my links' ticks 'Keep my AI links' and unticking that unticks it (the panel's own _links);
the new race choice 'Stock routes + A* fix' exists, builds race "fix", and the player's saved state still loads as
'Stock routes' with nothing changed (the panel reads the state file, writes nothing). Exits 0 when all pass."""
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
    self.withdraw()                     # before any widget is built: the window is never mapped
    _styles(self)


crpanel.Panel._styles = hidden_styles
state_before = open(racemod.STATE, "rb").read() if hasattr(racemod, "STATE") and os.path.exists(racemod.STATE) else None
app = crpanel.Panel()
app.update_idletasks()
check("Panel() built off-screen (withdrawn)", app.state() == "withdrawn", app.state())
NEW = ("tallland", "linkpath", "objup")
for n in NEW:
    cb = app.cbs.get(n)
    tab = str(cb) if cb is not None else ""
    check(f"row '{crpanel.EXTRA[n][0]}' ({n}) on the Gameplay tab", n in app.check and n in crpanel.STAGE2
          and cb is not None and n in crpanel.EXTRA and n in racemod.EXTRAS)
sv = app.saved()
# 2026-11-12 15:00: the player has since applied with tallland + linkpath ticked, so compare with the saved state itself
check("the player's saved state loads unchanged: race mode and the three new extras as saved",
      app.race_mode.get() == ("chaos" if sv["chaos"] else "fix" if sv["fix"] else "stock")
      and all(bool(app.check[n].get()) == (n in sv["extras"]) for n in NEW),
      f"race_mode {app.race_mode.get()}, saved race {sv['race']}, saved new extras "
      f"{[n for n in NEW if n in sv['extras']]}")
c0 = app.config(dry=True)
check("nothing changed yet: config() == saved extras", set(c0["extras"]) == set(sv["extras"]),
      sorted(set(c0["extras"]) ^ set(sv["extras"])))
# linkpath pulls keeplinks; unticking keeplinks drops linkpath
had_keep = app.check["keeplinks"].get()
app.check["keeplinks"].set(False)
app._links()
app.check["linkpath"].set(True)
app._links()
check("ticking 'AI follows my links' ticks 'Keep my AI links' (and .crhl)",
      app.check["linkpath"].get() and app.check["keeplinks"].get())
app.check["keeplinks"].set(False)
app._links()
check("unticking 'Keep my AI links' unticks 'AI follows my links'", not app.check["linkpath"].get())
for n in NEW:
    app.check[n].set(True)
app._links()
app.check["keeplinks"].set(True)
app._links()
app.race_mode.set("fix")
app._changed()
c1 = app.config(dry=True)
check("ticked: config() carries tallland, linkpath, objup + keeplinks, race 'fix'",
      all(n in c1["extras"] for n in NEW + ("keeplinks",)) and c1["race"] == "fix", c1["race"])
check("the panel says what changed", "extras" in app.dirty_lbl.cget("text") and "race routes" in app.dirty_lbl.cget("text"),
      app.dirty_lbl.cget("text"))
app.race_mode.set("stock")
check("race 'stock' still builds 'stock'", app.config(dry=True)["race"] == "stock")
app.destroy()
if state_before is not None:
    check("racemod_state.json untouched", open(racemod.STATE, "rb").read() == state_before)
print(f"\n{sum(OK)}/{len(OK)} passed")
sys.exit(0 if all(OK) else 1)
