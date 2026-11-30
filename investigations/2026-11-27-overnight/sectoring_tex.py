r"""sectoring_tex.py - READ ONLY: the lane paint texture (the 'Sectoring' picture): its name, format, and a dump to look at."""
import os
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402

DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
tex, _ = crpak.read_index(rf"{DATA}\Textures.hdr")
pak = open(rf"{DATA}\Textures.pak", "rb").read()
out = os.path.dirname(os.path.abspath(__file__))
for n, s, o in tex:
    if "sector" in n.lower() or "surfaces" in n.lower():
        b = pak[o:o + s]
        print(n, s, b[:4])
        if "sector" in n.lower():
            ext = ".dds" if b[:4] == b"DDS " else ".jpg"
            p = os.path.join(out, "sectoring" + ext)
            open(p, "wb").write(b)
            print("  written", p)
