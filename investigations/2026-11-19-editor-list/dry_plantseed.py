r"""dry_plantseed.py (2026-11-20): two DRY racemod builds of the player's saved settings (crpanel_apply.json is only read):
  1  as saved (no plantseed)            -> must still be the 84650df8 build of 2026-11-19 (my racemod edits changed nothing else)
  2  as saved + plantseed               -> must differ from 1 ONLY at the site 0x0042ed4c (10 bytes) and the 72-byte cave
Outputs in the scratch folder given as argv[1]."""
import json
import os
import subprocess
import sys
import zlib

W = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, W)
import racemod  # noqa: E402

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
saved = json.load(open(os.path.join(W, "crpanel_apply.json"), encoding="utf-8"))
assert "plantseed" not in saved["extras"]
builds = {}
for tag, extra in (("saved", []), ("plantseed", ["plantseed"])):
    d = dict(saved, extras=saved["extras"] + extra, dry_run=True)
    jp = os.path.join(out, f"dry_{tag}.json")
    json.dump(d, open(jp, "w", encoding="utf-8"), indent=1)
    exe = os.path.join(out, f"dry_{tag}.exe")
    if os.path.exists(exe):
        os.remove(exe)
    p = subprocess.run([sys.executable, os.path.join(W, "racemod.py"), "setup", jp], cwd=W, capture_output=True, text=True,
                       env=dict(os.environ, RACEMOD_DRY_OUT=exe))
    tail = "\n".join(p.stdout.strip().splitlines()[-4:])
    print(f"--- {tag}: exit {p.returncode}\n{tail}\n{p.stderr.strip()[-600:]}")
    builds[tag] = open(exe, "rb").read()
    print(f"    {tag}: {len(builds[tag])} bytes, crc32 {zlib.crc32(builds[tag]):08x}")

a, b = builds["saved"], builds["plantseed"]
print(f"saved build crc {zlib.crc32(a):08x} (2026-11-19 dry build with the tallland box: 84650df8)")
inst = open(r"C:\Program Files (x86)\GameTop.com\City Racing RE\game.exe", "rb").read()
print(f"installed RE game.exe crc {zlib.crc32(inst):08x} (read only)")
assert len(a) == len(b)
diff = [i for i in range(len(a)) if a[i] != b[i]]
secs = racemod.sections(a)


def va_of(off):
    for base, v, r, rs in secs:
        if r <= off < r + rs:
            return base + off - r
    return None


site, cave = racemod.PATCHES["plantseed"][0], racemod.PATCHES["plantseed"][1]
allowed = set(range(site[0], site[0] + len(site[2]))) | set(range(cave[0], cave[0] + len(cave[2])))
vas = [va_of(i) for i in diff]
bad = [hex(v) if v else f"file+{i:#x}" for i, v in zip(diff, vas) if v not in allowed]
print(f"plantseed build differs from the saved build at {len(diff)} bytes; outside the site + cave: {bad[:20] or 'none'}")
ranges = sorted(set(vas))
print(f"    first {hex(ranges[0]) if ranges else '-'} last {hex(ranges[-1]) if ranges else '-'}")
print("RESULT", "OK" if not bad and zlib.crc32(a) == 0x84650DF8 else "CHECK")
