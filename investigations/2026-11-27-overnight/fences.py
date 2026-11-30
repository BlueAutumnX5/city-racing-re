r"""fences.py - READ ONLY: the player's custom (scaled) bridge models in the Editor copy: list them, print one model .obj text,
and where they are placed (StaticObjects.obj lines naming them)."""
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402

DATA = r"D:\Projects Overflow\City Racing Editor\Data"
for arc in ("Objects", "World"):
    entries, _ = crpak.read_index(rf"{DATA}\{arc}.hdr")
    pak = open(rf"{DATA}\{arc}.pak", "rb").read()
    custom = [(n, s, o) for n, s, o in entries if "/custom/" in n.lower()]
    print(f"{arc}: {len(custom)} custom entries")
    shown = False
    for n, s, o in custom:
        print(f"  {n}  {s} bytes")
        if n.lower().endswith(".obj") and "bridge" in n.lower() and not shown:
            txt = bytes(b ^ 0x80 for b in pak[o:o + s]).decode("latin1") if arc == "Objects" else pak[o:o + s].decode("latin1", "replace")
            print("----- " + n)
            print(txt[:3000])
            print("-----")
            shown = True
# where the custom bridges stand
entries, _ = crpak.read_index(rf"{DATA}\Objects.hdr")
pak = open(rf"{DATA}\Objects.pak", "rb").read()
for n, s, o in entries:
    if n.lower().endswith("staticobjects.obj"):
        t = bytes(b ^ 0x80 for b in pak[o:o + s]).decode("latin1")
        for line in t.split("\r\n"):
            if "custom" in line.lower():
                print(f"{n}: {line.strip()}")
