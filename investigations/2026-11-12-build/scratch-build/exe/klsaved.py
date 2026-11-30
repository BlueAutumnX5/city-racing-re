"""keeplinks on the player's map: does the patched load equal the links SAVED in GlobalRoute.dat?"""
import os
import struct
import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak
import worldlayer

for label, d in (("RE install", worldlayer.LIVE_DATA),):
    os.environ["RACESIM_WORLD"] = d
    import racesim
    b = racesim.Sim(["modsect", "hlsect", "keeplinks"])
    e, _, p, _ = crpak.load_archive(d, "World")
    f = {n: pl for (n, _, _), pl in zip(e, p)}["Data/Landscape/GlobalRoute.dat"]
    same = diff = 0
    ex = []
    for i in b.k3:
        rec = bytes(b.mu.mem_read(racesim.ROUTE + i * 48, 48))
        got = [(struct.unpack_from("<I", rec, 0x10 + 4 * s)[0] - racesim.ROUTE) // 48 for s in range(min(rec[0x20], 4))]
        fr = f[i * 48:i * 48 + 48]
        saved = [(struct.unpack_from("<I", fr, 0x10 + 4 * s)[0] - racesim.ROUTE) // 48 for s in range(min(fr[0x20], 4))]
        sh = 126545 - 20281
        if sorted(got) == sorted(x - sh for x in saved):
            same += 1
        else:
            diff += 1
            ex.append((i, got, saved, fr[0x20]))
    print(label, "patched == saved:", same, "differ:", diff, ex[:5])
