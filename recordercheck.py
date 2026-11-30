"""recordercheck.py - racemod `recorder` (the DEBUG RECORDER, 2026-11-26) on REAL Windows with the REAL crdrive.dll
(racemod.DT_DLL_SRC = the Apply path; with_dll.py points it at a WIP build). The emulator checks stub Windows away, so
rust\\rectest (a 32-bit program whose own image covers the game's fixed addresses, like game.exe's) loads the DLL with
fake game memory, drives the player's step for 7 s, presses F9, blames a racer, leaves a cop standing, changes a car's
state, makes a slow frame, then exits the process (DllMain detach). This reads the log it wrote:
  1 a file "Play logs\\<date> <time>.log" next to the program, a header + the settings line
  2 your driving 2x/s (on the road 1/3 the test put under you), the frame stats + near cars 1x/s (nearest first)
  3 F9 = MARK #1 at your position; the police blame; a STATE change; a STUCK cop after 5 s with its ground; a HITCH
  4 the last line EXIT clean, nothing dropped
  5 the panel box OFF: no Play logs folder at all
  6 the on-screen line (rechud): cr_overlay draws the last event with the game's font functions (stand-ins at
    0x00470360 / 0x00470260 record the thiscall arguments), and nothing with no HUD, +132 = 0 or the recorder off
    recordercheck.py      exit 0 = all passed"""
import glob
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, ROOT)
import racemod  # noqa: E402

HOST = os.path.join(ROOT, r"rust\rectest\target\i686-pc-windows-msvc\release\rectest.exe")
OK = []


def check(what, ok):
    OK.append(bool(ok))
    print(("  OK    " if ok else "  FAIL  ") + what)


def run(dll, *extra):
    d = tempfile.mkdtemp(prefix="rectest_")
    exe = os.path.join(d, "rectest.exe")
    shutil.copy2(HOST, exe)
    p = subprocess.run([exe, dll, *extra], capture_output=True, text=True, timeout=120)
    logs = glob.glob(os.path.join(d, "Play logs", "*.log"))
    text = open(logs[0], encoding="ascii", errors="replace").read() if logs else ""
    folder = os.path.isdir(os.path.join(d, "Play logs"))
    shutil.rmtree(d, ignore_errors=True)
    return p, logs, text, folder


def main():
    if not os.path.exists(HOST):
        b = subprocess.run(["cargo", "build", "--release", "--target", "i686-pc-windows-msvc"],
                           cwd=os.path.join(ROOT, r"rust\rectest"), capture_output=True, text=True)
        if b.returncode != 0 or not os.path.exists(HOST):
            print("  FAIL  rust\\rectest does not build:", b.stderr[-400:])
            return 1
    dll = racemod.DT_DLL_SRC
    print("crdrive.dll:", dll)
    p, logs, text, _ = run(dll)
    lines = text.splitlines()
    tag = lambda t: [ln for ln in lines if ln.split(" ", 2)[1:2] == [t]]
    check(f"1 one log file in Play logs ({os.path.basename(logs[0]) if logs else 'none'}), the program exited cleanly "
          f"({p.returncode})", len(logs) == 1 and p.returncode == 0
          and re.fullmatch(r"\d{4}-\d\d-\d\d \d\d-\d\d-\d\d\.log", os.path.basename(logs[0])))
    check("1 the header and the settings line (CRDV, the recorder's +128 = 1)",
          lines and lines[0].startswith("0.000 HDR City Racing RE debug recorder") and len(tag("HDR")) == 2
          and tag("HDR")[1].split()[3] == "56445243" and tag("HDR")[1].split()[3 + 32] == "00000001")
    you = tag("YOU")
    check(f"2 your driving twice a second: {len(you)} lines in 7 s, on the road under you (road 1/3), wanted / lightbar",
          12 <= len(you) <= 16 and all("road 1/3" in y and "wanted 0.12 bar 1" in y for y in you))
    sec, car = tag("SEC"), tag("CAR")
    first = [c for c in car if c.startswith(car[0].split()[0] + " ")] if car else []
    check(f"2 the frame stats + the near cars each second ({len(sec)} SEC, {len(car)} CAR); nearest first; the racer "
          f"900 m away never in the snapshot",
          6 <= len(sec) <= 8 and len(first) == 2 and " cop " in first[0] and " traffic " in first[1]
          and not any(" racer " in c for c in car))
    mark = tag("MARK")
    check(f"3 F9: {mark[0][:60] if mark else 'no MARK'}",
          len(mark) == 1 and "#1 at 100.0,20.0,-50.0 (F9)" in mark[0])
    pol = tag("POL")
    check(f"3 the police: {pol[0][6:80] if pol else 'no POL line'}",
          len(pol) == 1 and "racer for a pedestrian heat 0.40" in pol[0])
    st = tag("STATE")
    check(f"3 a state change: {st[0][6:80] if st else 'none'}", len(st) == 1 and "traffic 2/2 -> traffic 5/2" in st[0])
    stuck = tag("STUCK")
    check(f"3 a cop standing 5 s: {stuck[0][6:110] if stuck else 'none'}",
          len(stuck) == 1 and " cop state 2/2 for 5 s at 130.0,20.0,-50.0 above ground 0.5 road 0/0" in stuck[0])
    hitch = tag("HITCH")
    check(f"3 the slow frame: {hitch}", len(hitch) == 1 and 300 <= int(hitch[0].split()[2]) <= 450)
    check(f"4 the last line: {lines[-1] if lines else ''}",
          lines and lines[-1].split(" ", 2)[1] == "EXIT" and "lines dropped 0" in lines[-1] and "marks 1" in lines[-1])
    ov = {ln.split()[1]: ln for ln in p.stdout.splitlines() if ln.startswith("OVERLAY ")}
    on = ov.get("on", "")
    want = ("OVERLAY on lineh 1 text 1 font 1 hscale 0.525 x 0 y 250 col ffffff00 scale 0.525 z 0 "
            "|REC  POL blame ")
    check(f"6 the on-screen line (rechud): cr_overlay draws the last event once with the overlay's font, size, yellow, "
          f"one row under its 20 lines (y = 20 x 12.5): {on[8:] or ov.get('none', 'no OVERLAY line')[8:]}",
          on.startswith(want) and on.endswith("racer for a pedestrian heat 0.40|"))
    check("6 the on-screen line draws nothing with no HUD or with +132 = 0",
          all(k in ov and " lineh 0 text 0 " in ov[k] for k in ("nohud", "flag0")))
    p, logs, text, folder = run(dll, "off")
    check(f"5 the panel box OFF: no Play logs folder, no file (exit {p.returncode})",
          p.returncode == 0 and not folder and not logs)
    rec_off = [ln for ln in p.stdout.splitlines() if ln.startswith("OVERLAY recoff")]
    check("6 the recorder OFF: the on-screen line draws nothing even when wanted",
          len(rec_off) == 1 and " lineh 0 text 0 " in rec_off[0])
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
