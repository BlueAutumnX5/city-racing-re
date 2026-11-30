"""Point the project's tools at renamed folders (player 2026-10-31: "City Racing Corrupt" -> "City Racing RE";
the corruption experiments come later, on a separate pristine copy).

    rename_paths.py backups     D:\\...\\City Racing (old name) backups -> City Racing RE backups
    rename_paths.py game        C:\\...\\GameTop.com\\City Racing Corrupt -> City Racing RE
    rename_paths.py memory      copy Claude Code's project memory to the renamed folder's key

Works on raw bytes (encodings and line endings untouched). Skips backups\\ (history copies), extracted\\
(game data) and __pycache__. Prints every file it changes."""
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SKIP_DIRS = {"backups", "extracted", "__pycache__", "target", ".git"}
TEXT_EXT = {".py", ".bat", ".ps1", ".cs", ".json", ".toml", ".rs", ".md", ".txt", ".ini", ".cfg", ".iss"}
PAIRS = {
    "backups": [(" ".join(["City Racing", "Corrupt", "backups"]), "City Racing RE backups")],
    "game": [(sep.join(["GameTop.com", "City Racing Corrupt"]), sep.join(["GameTop.com", "City Racing RE"]))
             for sep in ("\\", "/", "\\\\")],
}
MEM_ROOT = os.path.join(os.path.expanduser("~"), ".claude", "projects")
MEM_OLD = "C--Program-Files--x86--GameTop-com-City-Racing-Corrupt"
MEM_NEW = "C--Program-Files--x86--GameTop-com-City-Racing-RE"


def rewrite(pairs, root=HERE):
    changed = 0
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for fn in filenames:
            p = os.path.join(dirpath, fn)
            if os.path.splitext(fn)[1].lower() not in TEXT_EXT or os.path.samefile(p, __file__):
                continue
            data = open(p, "rb").read()
            new = data
            for old, rep in pairs:
                new = new.replace(old.encode(), rep.encode())
            if new != data:
                open(p, "wb").write(new)
                changed += 1
                print(f"  updated {os.path.relpath(p, root)}")
    return changed


def copy_memory():
    src, dst = os.path.join(MEM_ROOT, MEM_OLD, "memory"), os.path.join(MEM_ROOT, MEM_NEW, "memory")
    if not os.path.isdir(src):
        print(f"no memory at {src}")
        return 0
    os.makedirs(dst, exist_ok=True)
    n = 0
    for fn in os.listdir(src):
        s, d = os.path.join(src, fn), os.path.join(dst, fn)
        if os.path.isfile(s):
            shutil.copyfile(s, d)
            n += 1
    print(f"  copied {n} memory files to {dst}")
    rewrite(PAIRS["game"] + PAIRS["backups"], root=dst)
    return n


GAMETOP = r"C:\Program Files (x86)\GameTop.com"
OLD_DIR = os.path.join(GAMETOP, " ".join(["City Racing", "Corrupt"]))
NEW_DIR = os.path.join(GAMETOP, "City Racing RE")
PY = sys.executable
REPORT = os.path.join(HERE, "rename_report.txt")


def finish():
    """The whole game-folder rename, run by 'Rename game folder to City Racing RE.bat' while Claude and the
    game are closed: admin rename, tools + memory updated, every check run, report written."""
    import hashlib
    import json
    import subprocess
    lines = []

    def say(s):
        print(s)
        lines.append(s)

    def manifest(root):
        out = {}
        for dp, _, fns in os.walk(root):
            for fn in fns:
                p = os.path.join(dp, fn)
                out[os.path.relpath(p, root)] = hashlib.sha256(open(p, "rb").read()).hexdigest()
        return out

    if not os.path.isdir(NEW_DIR):
        if not os.path.isdir(OLD_DIR):
            say(f"FAILED: neither {OLD_DIR} nor {NEW_DIR} exists")
            return 1
        if subprocess.run(["tasklist", "/fi", "imagename eq game.exe"], capture_output=True,
                          text=True).stdout.lower().count("game.exe"):
            say("FAILED: the game is running - close it and run this again")
            return 1
        before = manifest(OLD_DIR)
        say(f"game folder: {len(before)} files fingerprinted")
        say("renaming (approve the Windows admin prompt)...")
        import base64
        cmd = f"Rename-Item -LiteralPath '{OLD_DIR}' -NewName 'City Racing RE' -ErrorAction Stop"
        enc = base64.b64encode(cmd.encode("utf-16-le")).decode()
        subprocess.run(["powershell", "-NoProfile", "-Command",
                        f"Start-Process powershell -Verb RunAs -Wait -ArgumentList '-NoProfile -EncodedCommand {enc}'"])
        if not os.path.isdir(NEW_DIR):
            say("FAILED: the folder was not renamed. Is Claude (or a terminal / Explorer window) still open in "
                "it? Close it and run this again. Nothing else was changed.")
            return 1
        after = manifest(NEW_DIR)
        say(f"renamed. {len(after)} files, all identical to before: {after == before}")
    else:
        say(f"the game folder is already {NEW_DIR}")

    say("\n-- tools")
    say(f"{rewrite(PAIRS['game'])} file(s) point at the new folder")
    left = []
    for dp, dns, fns in os.walk(HERE):
        dns[:] = [d for d in dns if d not in SKIP_DIRS]
        for fn in fns:
            p = os.path.join(dp, fn)
            if os.path.splitext(fn)[1].lower() in TEXT_EXT and not os.path.samefile(p, __file__):
                if any(o.encode() in open(p, "rb").read() for o, _ in PAIRS["game"] + PAIRS["backups"]):
                    left.append(os.path.relpath(p, HERE))
    say(f"files still naming an old folder: {left or 'none'}")
    say("\n-- memory")
    say(f"{copy_memory()} memory file(s) copied to the City Racing RE project")

    say("\n-- checks")
    dry = os.path.join(HERE, "rename_dry.json")
    json.dump({"race": "keep", "dry_run": True}, open(dry, "w"))
    checks = [("rebuild from your saved settings = installed game.exe", [PY, "racemod.py", "setup", dry], "IDENTICAL"),
              ("livery + engine sound emulator tests", [PY, "liverysim.py"], "checks passed"),
              ("old manual-gearbox emulator tests", [PY, "drivesim.py"], "checks passed"),
              ("real gearboxes emulator tests", [PY, "drivesim2.py"], "checks passed")]
    ok_all = True
    for label, cmd, key in checks:
        r = subprocess.run(cmd, cwd=HERE, capture_output=True, text=True)
        last = [l for l in (r.stdout + r.stderr).splitlines() if key in l or "FAIL" in l.upper()]
        good = r.returncode == 0 and bool(last) and "FAIL" not in last[-1].upper()
        ok_all &= good
        say(f"  {'OK ' if good else 'BAD'} {label}: {last[-1].strip() if last else (r.stdout + r.stderr)[-300:]}")
    os.remove(dry)
    probe = ("import sys, os; sys.path.insert(0, r'%s'); import racemod, cartuner, crpanel; "
             "assert os.path.exists(racemod.GAME), racemod.GAME; assert os.path.exists(racemod.STOCK); "
             "print(len(cartuner.read_cars(cartuner.LIVE_DATA)), 'cars read;', racemod.GAME)" % HERE)
    r = subprocess.run([PY, "-c", probe], cwd=HERE, capture_output=True, text=True)
    good = r.returncode == 0
    ok_all &= good
    say(f"  {'OK ' if good else 'BAD'} panel, racemod and Car Tuner find the game: {(r.stdout + r.stderr).strip()[-300:]}")
    say(f"\n{'ALL GOOD' if ok_all else 'SOMETHING FAILED - tell Claude'} - open Claude in {NEW_DIR} next time.")
    open(REPORT, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    return 0 if ok_all else 1


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what in PAIRS:
        print(f"{rewrite(PAIRS[what])} file(s) updated")
    elif what == "memory":
        copy_memory()
    elif what == "finish":
        sys.exit(finish())
    else:
        print(__doc__)
        sys.exit(2)
