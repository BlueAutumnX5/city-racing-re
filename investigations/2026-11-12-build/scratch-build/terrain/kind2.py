import struct, statistics
D = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
hdr = open(D + r"\World.hdr", "rb").read()
pak = open(D + r"\World.pak", "rb").read()

def find(name):
    want = name.lower().encode()
    i = 0
    while i < len(hdr):
        end = hdr.index(b"\0", i)
        if end + 9 > len(hdr):
            return None
        size, off = struct.unpack_from("<II", hdr, end + 1)
        nm = bytes(b ^ 0x80 for b in hdr[i:end]).lower().replace(b"\\", b"/")
        if nm == want:
            return size, off
        i = end + 9

s, o = find("Data/Landscape/AltitudeMap.dat")
h = struct.unpack_from("<360000f", pak, o)
s2, o2 = find("Data/Landscape/GlobalRoute.dat")
g = pak[o2:o2 + s2]
n = s2 // 48
print("records", n, "size", s2)

def bil(x, z):
    fx = min(max((x + 1200) / 4, 0), 598.999)
    fz = min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    a = h[r * 600 + c] * (1 - u) + h[r * 600 + c + 1] * u
    b = h[(r + 1) * 600 + c] * (1 - u) + h[(r + 1) * 600 + c + 1] * u
    return a * (1 - v) + b * v

by = {}
for i in range(n):
    k = g[i * 48]
    x, y, z = struct.unpack_from("<3f", g, i * 48 + 4)
    by.setdefault(k, []).append(y - bil(x, z))
for k, d in sorted(by.items()):
    d.sort()
    q = lambda p: d[min(len(d) - 1, int(p * len(d)))]
    print(k, len(d), "p1 %.3f p10 %.3f p50 %.3f p90 %.3f p99 %.3f max %.3f >1m %d" % (q(.01), q(.1), q(.5), q(.9), q(.99), d[-1], sum(1 for v in d if v > 1.0)))

from collections import Counter
print('degree by kind', {k: Counter(g[i*48+0x20] for i in range(n) if g[i*48]==k).most_common(4) for k in range(5)})
