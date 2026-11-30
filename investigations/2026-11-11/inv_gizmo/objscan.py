import sys, os, struct, math, collections
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak

FACT = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
EDIT = r"D:\Projects Overflow\City Racing Editor\Data"
RE = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"

def objects(data):
    ents, _ = crpak.read_index(os.path.join(data, "Objects.hdr"))
    blob = open(os.path.join(data, "Objects.pak"), "rb").read()
    return {n: crpak.xor80(blob[o:o+s]) for n, s, o in ents}

def world_sizes(data):
    ents, _ = crpak.read_index(os.path.join(data, "World.hdr"))
    return {n.replace("\\", "/").lower(): s for n, s, o in ents}

def triple(l):
    f = 32
    def at(a, b):
        try: return float(l[a:b].strip())
        except: return 0.0
    return [at(f, f+8), at(f+9, f+17), at(f+18, len(l))]

def placements(objs):
    out = []
    for n, t in objs.items():
        if not n.lower().endswith("staticobjects.obj"): continue
        lines = t.decode("latin-1").split("\r\n")
        i = 3
        while i + 2 < len(lines) and not lines[i].startswith("////"):
            out.append((n, lines[i][32:], triple(lines[i+1]), triple(lines[i+2]), lines[i+3] if i+3 < len(lines) else None))
            i += 4
    return out

for label, data in (("factory", FACT), ("editor", EDIT), ("RE", RE)):
    try:
        objs = objects(data)
    except Exception as e:
        print(label, "ERR", e); continue
    pl = placements(objs)
    pitched = [p for p in pl if abs(p[3][1] - p[2][1]) > 0.005]
    dists = [math.dist(p[2], p[3]) for p in pl]
    nonblank4 = [p for p in pl if p[4] not in ("", None)]
    print(f"{label}: {len(pl)} placements, pitched {len(pitched)}, look dist min {min(dists):.2f} max {max(dists):.2f}, non-blank 4th line {len(nonblank4)}")
    for p in pitched[:8]:
        d = [p[3][k]-p[2][k] for k in range(3)]
        print("   pitched", p[1], p[2], "dy", round(d[1], 3), "pitch deg", round(math.degrees(math.atan2(d[1], math.hypot(d[0], d[2]))), 2))
    if label == "factory":
        fobjs = objs

# model descriptors
names = collections.Counter(p[1] for p in placements(fobjs))
ws = world_sizes(FACT)
def show(name):
    t = fobjs.get(name) or fobjs.get(name.replace("/", "\\"))
    if t is None:
        for k in fobjs:
            if k.replace("\\", "/").lower() == name.lower():
                t = fobjs[k]; break
    print("=====", name)
    print(t.decode("latin-1") if t else "MISSING")
for n in ["Data/Static/Decors/Lamps/Main01.obj"] + [n for n, _ in names.most_common(400) if "/Buildings/" in n][:2] + [n for n, _ in names.most_common() if "/Garbages/" in n][:1]:
    show(n)

# keys used across all model descriptors
keys = collections.Counter()
for n, t in fobjs.items():
    if n.lower().startswith("data/static/") and n.lower().endswith(".obj"):
        for l in t.decode("latin-1").split("\r\n"):
            if ":" in l and not l.startswith("//"):
                keys[l.split(":")[0].strip()] += 1
print("KEYS", keys.most_common(60))
