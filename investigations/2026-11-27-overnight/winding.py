r"""winding.py - READ ONLY: which way do shipped slot-form models wind their front faces? For slot 0 of some shipped objects:
the geometric normal cross(b - a, c - a) against the stored vertex normals (sum), per triangle: how many agree / disagree."""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402

DATA = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
entries, _ = crpak.read_index(rf"{DATA}\World.hdr")
pak = open(rf"{DATA}\World.pak", "rb").read()
want = [n for n, s, o in entries if n.lower().startswith("data/static/") and n.lower().endswith(".msh")][:60] + ["Data/Static/Decors/Lamps/Main01.msh", "Data/Static/Bridges/Type-01/S055.msh", "Data/Static/Nature/Stones/Main01S1.msh",
        "Data/Static/Buildings/Towers/Tower 01/Main.msh", "Data/Static/JumpSites/01/Main.msh"]
byname = {n.lower(): (s, o) for n, s, o in entries}
for w in want:
    if w.lower() not in byname:
        # nearest name with the same folder
        cand = [n for n, s, o in entries if n.lower().startswith(w.lower().rsplit("/", 1)[0]) and n.lower().endswith(".msh")]
        if not cand:
            print("missing", w)
            continue
        w = cand[0]
    s, o = byname[w.lower()]
    b = pak[o:o + s]
    nv = struct.unpack_from("<16I", b, 0x40)
    nt = struct.unpack_from("<16I", b, 0x80)
    used = [i for i in range(16) if nv[i]]
    at = 0xC0 + 40 * len(used)
    agree = disagree = 0
    for i in used:
        verts = [struct.unpack_from("<8f", b, at + k * 32) for k in range(nv[i])]
        ix = at + nv[i] * 32
        idx = struct.unpack_from(f"<{nt[i] * 3}H", b, ix)
        if i == 0:
            for k in range(nt[i]):
                if max(idx[3 * k:3 * k + 3]) >= len(verts):
                    break
                a, c1, c2 = verts[idx[3 * k]], verts[idx[3 * k + 1]], verts[idx[3 * k + 2]]
                e1 = [c1[j] - a[j] for j in range(3)]
                e2 = [c2[j] - a[j] for j in range(3)]
                g = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
                n = [a[3 + j] + c1[3 + j] + c2[3 + j] for j in range(3)]
                d = sum(g[j] * n[j] for j in range(3))
                if d > 0:
                    agree += 1
                elif d < 0:
                    disagree += 1
        at = ix + nt[i] * 6
    print(f"{w}: slot 0 triangles whose cross(b-a, c-a) points WITH the stored normal {agree}, AGAINST it {disagree}")

