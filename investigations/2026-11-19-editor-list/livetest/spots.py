r"""spots.py - READ ONLY: where to test batch 1 on the player's world (the Editor copy's files).
  - the highest land per 120 m part (the view-box test needs land well over 80 m)
  - every bridge object (tool 8's B switch test)"""
import os
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-12-build\livetest")
import crpak  # noqa: E402

SRC = r"D:\Projects Overflow\City Racing Editor"
e, _, p, _ = crpak.load_archive(os.path.join(SRC, "Data"), "World")
files = {n: pl for (n, _, _), pl in zip(e, p)}
H = struct.unpack("<360000f", files["Data/Landscape/AltitudeMap.dat"])
parts = []
for zz in range(20):
    for xx in range(20):
        best = max((H[(zz * 30 + r) * 600 + xx * 30 + c], r, c) for r in range(30) for c in range(30))
        if best[0] > 80:
            r, c = zz * 30 + best[1], xx * 30 + best[2]
            parts.append((best[0], xx, zz, 4 * c - 1200, 1200 - 4 * r))
parts.sort(reverse=True)
print(f"parts with land over 80 m: {len(parts)}")
for h, xx, zz, x, z in parts[:12]:
    print(f"  part {xx:02}_{zz:02}: top {h:6.1f} m at ({x:.0f}, {z:.0f})")
import tlive_lib  # noqa: E402
tlive_lib.DST = SRC          # read the player's copy (read only)
objs, _ = tlive_lib.lists()
br = [o for o in objs if "/bridges/" in o[0].lower()]
print(f"bridges: {len(br)}")
for name, pos, look, up in br[:60]:
    g = H[int((1200 - pos[2]) / 4) * 600 + int((pos[0] + 1200) / 4)]
    print(f"  {name.strip()[:60]:<60} at ({pos[0]:8.1f}, {pos[1]:6.1f}, {pos[2]:8.1f}) land {g:6.1f}"
          f"{'  rolled' if up and abs(up[1]) < 0.99 else ''}")
