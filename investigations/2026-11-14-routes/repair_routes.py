r"""repair_routes.py - lift AI route cells that sit UNDER the ground back to the ground + 0.1 m (the factory rule), in the
World Editor copy's World.pak, which is where World Apply reads the routes from (worldlayer.plan: read_routes(EDITOR_DATA)).
2026-11-14, the player chose "Editor fix only": no game patch; the repaired cells reach the game on the player's next World Apply.

Only the y of kind 3 (traffic) cells with y < ground(x, z) is changed, in place, nothing else; the archive
keeps its size and its index. Dry run by default; --write makes a backup of World.hdr + World.pak first and needs the Editor
(and the game) closed.
Usage: repair_routes.py [--write]
"""
import datetime
import hashlib
import os
import shutil
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import buried as b  # noqa: E402  (puts the work folder on sys.path)
import worldlayer  # noqa: E402

LIFT = 0.1          # rust/crworld grid::GROUND_LIFT
BACKUPS = os.path.join(b.WORK, "backups", "routeheight-2026-11-14")


def running():
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq game.exe", "/NH"], capture_output=True, text=True).stdout
    return "game.exe" in out.lower()


def sha(p):
    return hashlib.sha256(open(p, "rb").read()).hexdigest()[:16]


def main():
    write = "--write" in sys.argv
    data = b.EDITOR
    raw, go, _ = worldlayer.read_routes(data)
    _, A = b.world(data)
    fixes = []
    for i in range(b.S * b.S):
        k = struct.unpack_from("<I", raw, i * 48)[0]
        if k != 3:   # traffic only: pavement (4) sits a few cm under on the factory map too, people take the terrain's height
            continue
        x, h, z = struct.unpack_from("<3f", raw, i * 48 + 4)
        gr = b.ground(A, x, z)
        if h < gr:
            fixes.append((i, k, x, z, h, gr + LIFT))
    print(f"{data}: {len(fixes)} traffic route cells under the ground")
    for i, k, x, z, h, y in sorted(fixes, key=lambda f: f[4] - f[5]):
        print(f"  kind {k} ({x:7.1f},{z:7.1f})  {h:7.2f} -> {y:7.2f}  (+{y - h:.2f})")
    if not write or not fixes:
        print("dry run: nothing written" if fixes else "nothing to do")
        return 0
    if running():
        print("REFUSED: game.exe is running (the World Editor or the game): close it first")
        return 1
    d = os.path.join(BACKUPS, "editor-world-" + datetime.datetime.now().strftime("%Y-%m-%d_%H%M%S"))
    os.makedirs(d)
    for n in ("World.hdr", "World.pak"):
        shutil.copy2(os.path.join(data, n), os.path.join(d, n))
        if sha(os.path.join(data, n)) != sha(os.path.join(d, n)):
            raise SystemExit(f"backup of {n} does not match")
    print("backup:", d)
    with open(os.path.join(data, "World.pak"), "r+b") as f:
        for i, k, x, z, h, y in fixes:
            f.seek(go + i * 48 + 8)
            f.write(struct.pack("<f", y))
    # read back: only those y values changed, everything else byte-identical
    after, _, _ = worldlayer.read_routes(data)
    old = open(os.path.join(d, "World.pak"), "rb").read()
    new = open(os.path.join(data, "World.pak"), "rb").read()
    diff = [o for o in range(len(old)) if old[o] != new[o]] if len(old) == len(new) else None
    want = {go + i * 48 + 8 + j for i, *_ in fixes for j in range(4)}
    ok = diff is not None and set(diff) <= want and all(
        abs(struct.unpack_from("<f", after, i * 48 + 8)[0] - y) < 1e-4 for i, k, x, z, h, y in fixes)
    left = sum(1 for i, k, x, h, z, off in b.points(after, A) if k == 3 and off < 0)
    print(f"read back: {len(diff or [])} bytes changed, all inside the {len(fixes)} y values: {ok}; cells under the ground now: {left}")
    return 0 if ok and left == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
