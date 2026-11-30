r"""policepanelcheck.py - the "Police chase: You / Racers / Traffic" tick boxes (racerchase, its chase_mask), built
OFF-SCREEN (withdrawn, never shown), 2026-11-22. Nothing is written: the state file is compared before / after.

  1. the row: You / Racers / Traffic, Traffic greyed out (racers first), showing the saved state
  2. Racers ticked -> the extra on (+ the drivetrain it needs), chase_mask 3; listed as changed
  3. You unticked -> mask 2 (racers only), still on
  4. You back, Racers unticked = the shipped game -> the extra off, the mask remembered
  5. unticking the drivetrain -> the boxes show the shipped game (You only)
  6. Undo changes -> the saved state
  7. dry-run builds (scratch settings) of masks 3 and 2: they build, self-check OK, the settings bytes right
"""
import json
import os
import struct
import subprocess
import sys
import tempfile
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
state_file = os.path.join(HERE, "racemod_state.json")
before = open(state_file, "rb").read()
app = crpanel.Panel()
app.update_idletasks()
ctl = app.v_extra["racerchase"]
cbs = [w for w in app.cbs["racerchase"].winfo_children() if isinstance(w, ttk.Checkbutton)]
names = [c.cget("text") for c in cbs]
check("1. three boxes You / Racers / Traffic", names == ["You", "Racers", "Traffic"], names)
check("1. Traffic greyed out, You and Racers usable",
      [c.instate(["disabled"]) for c in cbs] == [False, False, True], [c.instate(["disabled"]) for c in cbs])
saved_on = "racerchase" in racemod.load_state().get("extras", [])
shown = [ctl.vars[b].get() for b in (1, 2, 4)]
saved_mask = int(racemod._saved("chase_mask", racemod.CHASE_MASK_DEFAULT))
want = [bool(saved_mask & b) for b in (1, 2, 4)] if saved_on else [True, False, False]
check("1. shows the saved state", shown == want, (saved_on, shown))


def click(i):
    cbs[i].invoke()
    app.update_idletasks()
    return app.config(dry=True)


if not saved_on:
    c = click(1)
    check("2. Racers ticked: on + drivetrain ticked, chase_mask 3",
          "racerchase" in c["extras"] and "drivetrain" in c["extras"] and c["chase_mask"] == 3.0,
          (c["chase_mask"], [n for n in c["extras"] if n in ("racerchase", "drivetrain")]))
    check("2. the change is listed", "police chase" in app.dirty_lbl.cget("text").lower(), app.dirty_lbl.cget("text"))
    c = click(0)
    check("3. You unticked: racers only (mask 2), on", "racerchase" in c["extras"] and c["chase_mask"] == 2.0,
          c["chase_mask"])
    c = click(0)
    c = click(1)
    check("4. You only = the shipped game: off, the mask remembered (3)",
          "racerchase" not in c["extras"] and c["chase_mask"] == 3.0 and
          [ctl.vars[b].get() for b in (1, 2, 4)] == [True, False, False], (c["chase_mask"], c["extras"][:0]))
    c = click(1)
    app.check["drivetrain"].set(False)
    app._changed()
    app.update_idletasks()
    check("5. drivetrain unticked -> off, the boxes show You only",
          not app.check["racerchase"].get() and [ctl.vars[b].get() for b in (1, 2, 4)] == [True, False, False],
          [ctl.vars[b].get() for b in (1, 2, 4)])
else:
    check("2-5 skipped: the saved settings already have racerchase on (this test expects it off)", False)
app.load_saved()
app.update_idletasks()
shown = [ctl.vars[b].get() for b in (1, 2, 4)]
check("6. Undo changes -> the saved state", shown == want and app.check["racerchase"].get() == saved_on, shown)

# 7. dry builds through racemod setup, on a scratch settings file
for mask in (3, 2):
    st = racemod.load_state()
    cfg = {"extras": sorted(set(st.get("extras", [])) | {"racerchase", "drivetrain"}), "race": "keep",
           "dry_run": True, "panini": st.get("panini")}
    for n, v in racemod.VALUED.items():
        if v[0] in st:
            cfg[v[0]] = st[v[0]]
    cfg["chase_mask"] = float(mask)
    tmp = os.path.join(tempfile.gettempdir(), "policepanel_dry.json")
    json.dump(cfg, open(tmp, "w"))
    p = subprocess.run([sys.executable, "-W", "ignore", "racemod.py", "setup", tmp], cwd=HERE, capture_output=True,
                       text=True)
    dry = [ln for ln in p.stdout.splitlines() if "DRY RUN" in ln]
    ok_build = p.returncode == 0 and dry and "self-check OK" in dry[0]
    racemod.set_chase_mask(mask)
    sets = {va: new for va, _, new, _ in racemod.PATCHES["racerchase"] if racemod.DT_SETTINGS <= va < racemod.DT_SETTINGS + 128}
    racers = struct.unpack("<I", sets[racemod.DT_SETTINGS + 48])[0]
    never_you = struct.unpack("<I", sets[racemod.DT_SETTINGS + 56])[0]
    check(f"7. dry build of mask {mask}: builds, self-check OK, racers {racers}, never-you {never_you}",
          ok_build and racers == 1 and never_you == (0 if mask & 1 else 1), dry[0][:150] if dry else p.stdout[-400:])
racemod.set_chase_mask(racemod._saved("chase_mask", racemod.CHASE_MASK_DEFAULT))
app.destroy()
check("nothing written", open(state_file, "rb").read() == before)
print(f"\n{sum(OK)}/{len(OK)} passed")
sys.exit(0 if all(OK) else 1)
