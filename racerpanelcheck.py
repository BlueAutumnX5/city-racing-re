r"""racerpanelcheck.py - the "Racer driving" radio buttons (smartracers), built OFF-SCREEN (withdrawn, never shown),
2026-11-14 evening. Nothing is written: the state file is compared before / after.

  1. the row: three buttons Blind (shipped) / Reckless / Aware, showing the saved state
  2. Reckless -> the extra on (and the drivetrain it needs; racemod adds hlsect itself), racer_mode 1 in what Apply would build; Aware -> mode 2;
     Blind -> the extra off (the mode is remembered)
  3. unticking a needed extra (the drivetrain) -> the buttons show Blind
  4. the change shows in the "changed, not applied yet" line; Undo changes puts the saved state back
  5. a dry-run build (scratch settings, dry_run true) of Aware and Reckless: the door's mode byte in game.exe
"""
import json
import os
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
ctl = app.v_extra["smartracers"]
rbs = [w for w in app.cbs["smartracers"].winfo_children() if isinstance(w, ttk.Radiobutton)]
check("1. three buttons", [r.cget("text") for r in rbs] == ["Blind (shipped)", "Reckless", "Aware"],
      [r.cget("text") for r in rbs])
saved_on = "smartracers" in racemod.load_state().get("extras", [])
check("1. shows the saved state", (ctl.var.get() == "off") == (not saved_on), ctl.var.get())


def pick(i):
    rbs[i].invoke()
    app.update_idletasks()
    return app.config(dry=True)


c = pick(1)
check("2. Reckless: on + needs ticked, racer_mode 1",
      "smartracers" in c["extras"] and "drivetrain" in c["extras"] and c["racer_mode"] == 1.0,
      (c["racer_mode"], [n for n in c["extras"] if n in ("smartracers", "drivetrain")]))
check("4. the change is listed", "Racer driving" in app.dirty_lbl.cget("text") or "racer driving" in app.dirty_lbl.cget("text"),
      app.dirty_lbl.cget("text"))
c = pick(2)
check("2. Aware: on, racer_mode 2", "smartracers" in c["extras"] and c["racer_mode"] == 2.0, c["racer_mode"])
c = pick(0)
check("2. Blind: off, the mode remembered", "smartracers" not in c["extras"] and c["racer_mode"] == 2.0, c["racer_mode"])
pick(2)
app.check["drivetrain"].set(False)
app._changed()
app.update_idletasks()
check("3. drivetrain unticked -> shows Blind", ctl.var.get() == "off" and not app.check["smartracers"].get(), ctl.var.get())
app.load_saved()
app.update_idletasks()
check("4. Undo changes -> the saved state", (ctl.var.get() == "off") == (not saved_on), ctl.var.get())

# 5. dry builds
for mode in (2, 1):
    st = racemod.load_state()
    cfg = {"extras": sorted(set(st.get("extras", [])) | {"smartracers", "drivetrain"}), "race": "keep",
           "dry_run": True, "panini": st.get("panini")}
    for n, v in racemod.VALUED.items():
        if v[0] in st:
            cfg[v[0]] = st[v[0]]
    cfg["racer_mode"] = float(mode)
    tmp = os.path.join(tempfile.gettempdir(), "racerpanel_dry.json")
    json.dump(cfg, open(tmp, "w"))
    p = subprocess.run([sys.executable, "-W", "ignore", "racemod.py", "setup", tmp], cwd=HERE, capture_output=True, text=True)
    dry = [l for l in p.stdout.splitlines() if "DRY RUN" in l]
    ok_build = p.returncode == 0 and dry and "self-check OK" in dry[0]
    racemod.set_racer_mode(mode)
    blob = racemod.PATCHES["smartracers"][1][2]
    check(f"5. dry build with Aware/Reckless = {mode}: builds, self-check OK, push {mode} in the door",
          ok_build and bytes([0x6A, mode]) in blob, dry[0][:150] if dry else p.stdout[-300:])
racemod.set_racer_mode(racemod._saved("racer_mode", racemod.RACER_MODE_DEFAULT))
app.destroy()
check("nothing written", open(state_file, "rb").read() == before)
print(f"\n{sum(OK)}/{len(OK)} passed")
sys.exit(0 if all(OK) else 1)
