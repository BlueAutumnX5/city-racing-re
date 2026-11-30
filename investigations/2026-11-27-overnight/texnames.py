r"""texnames.py - READ ONLY: what Textures.pak holds for model textures (names, extensions, first bytes), and the textures
the shipped static models name in their descriptions."""
import collections
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402

DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
tex, _ = crpak.read_index(rf"{DATA}\Textures.hdr")
tpak = open(rf"{DATA}\Textures.pak", "rb").read()
names = {n.lower(): (n, s, o) for n, s, o in tex}
ext = collections.Counter(n.rsplit(".", 1)[-1].lower() for n, s, o in tex)
print("Textures.pak:", len(tex), "files, extensions", dict(ext))
for n, s, o in tex:
    if "roads02" in n.lower() or "infoscreen" in n.lower():
        print(f"  {n} {s} bytes, starts {tpak[o:o + 4]!r}")
objs, _ = crpak.read_index(rf"{DATA}\Objects.hdr")
opak = open(rf"{DATA}\Objects.pak", "rb").read()
seen = collections.Counter()
missing = []
for n, s, o in objs:
    if not n.lower().endswith(".obj") or "/landscape/" in n.lower():
        continue
    t = bytes(b ^ 0x80 for b in opak[o:o + s]).decode("latin1")
    for line in t.split("\r\n"):
        if line.startswith("Main Texture:") or "Texture" in line.split(":")[0]:
            v = line.split(":", 1)[1].strip()
            seen[v.rsplit(".", 1)[-1].lower()] += 1
            base = v.lower()
            alt = base.rsplit(".", 1)[0] + ".dds"
            if base not in names and alt not in names:
                missing.append((n, v))
print("texture names in model descriptions by extension:", dict(seen))
print("named in a description but neither it nor .dds in Textures.pak:", len(missing), missing[:8])
