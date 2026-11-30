import struct, sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
import common as C
H = struct.unpack("<360000f", C.pmap(C.RE, "World")["Data/Landscape/AltitudeMap.dat"])
HF = struct.unpack("<360000f", C.pmap(C.ST, "World")["Data/Landscape/AltitudeMap.dat"])
for lab, hm in (("player", H), ("factory", HF)):
    print(lab, "max", max(hm), "samples >80:", sum(h > 80 for h in hm), ">81:", sum(h > 81 for h in hm),
          ">160:", sum(h > 160 for h in hm))
# which vertices > 81, grouped west/east of x 950
west = [(4 * (i % 600) - 1200, 1200 - 4 * (i // 600), h) for i, h in enumerate(H) if h > 81 and 4 * (i % 600) - 1200 < 950]
east = [(4 * (i % 600) - 1200, 1200 - 4 * (i // 600), h) for i, h in enumerate(H) if h > 81 and 4 * (i % 600) - 1200 >= 950]
for n, g in (("Cliff A (west)", west), ("Cliff B (east)", east)):
    xs = [p[0] for p in g]; zs = [p[1] for p in g]
    print(n, "vertices >81 m:", len(g), "~area m2:", len(g) * 16, "x", min(xs), max(xs), "z", min(zs), max(zs),
          "height", round(min(p[2] for p in g), 2), "..", round(max(p[2] for p in g), 2))
# long bridge top approach profile along its axis, beyond the deck end (top end at z 783.96 heading -z)
print("ground along the long bridge axis past its top end (x 1046.3):")
for z in range(760, 830, 4):
    r = (1200 - z) // 4
    c = int((1046.3 + 1200) // 4)
    print("  z", z, "ground", round(H[r * 600 + c], 2), "factory", round(HF[r * 600 + c], 2))
