"""READ-ONLY: compare route cells (stock vs Editor copy vs RE install). Classify kind-3 links adjacent / far."""
import os, sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import worldlayer as wl

N, REC, CELLS = 600, 48, 360000
DISK = 0x01967a20

def load(d):
    b, go, wo = wl.read_routes(d)
    return b

def rec(b, i):
    return b[i*REC:(i+1)*REC]

def links(b, i):
    r = rec(b, i)
    deg = min(r[0x20], 4)
    out = []
    for s in range(deg):
        p = struct.unpack_from("<I", r, 0x10 + 4*s)[0]
        out.append((p - DISK) // REC)
    return out

def adj(a, c):
    return abs(a % N - c % N) <= 1 and abs(a // N - c // N) <= 1

def touching3(b, i):
    c, r = i % N, i // N
    n = 0
    for y in (r-1, r, r+1):
        for x in (c-1, c, c+1):
            if (x, y) != (c, r) and 0 <= x < N and 0 <= y < N and b[(y*N+x)*REC] == 3:
                n += 1
    return n

def survey(name, b, stock):
    k3 = [i for i in range(CELLS) if b[i*REC] == 3]
    far = []; near = 0
    for i in k3:
        for j in links(b, i):
            if adj(i, j): near += 1
            else: far.append((i, j))
    changed = [i for i in k3 if rec(b, i) != rec(stock, i)]
    new3 = [i for i in k3 if stock[i*REC] != 3]
    iso = [i for i in new3 if touching3(b, i) == 0]
    print(f"== {name}: kind3 {len(k3)}, links adjacent {near}, links FAR (not touching) {len(far)}")
    print(f"   kind3 cells changed vs stock {len(changed)}, new kind3 {len(new3)}, new kind3 with NO kind-3 cell touching {len(iso)}")
    # +0x21 / +0x22 / +0x23 / waypoint byte stats of new cells
    from collections import Counter
    wp = Counter(b[CELLS*REC + i] for i in new3)
    w21 = Counter(rec(b, i)[0x21] for i in new3)
    w23 = Counter(rec(b, i)[0x23] for i in new3)
    print("   new +0x21", w21.most_common(5), " waypointsmap", wp.most_common(5), " +0x23", w23.most_common(3))
    return k3, far, new3, iso

if __name__ == "__main__":
    stock = load(wl.STOCK_DATA)
    ed = load(wl.EDITOR_DATA)
    live = load(wl.LIVE_DATA)
    for nm, b in (("STOCK", stock), ("EDITOR copy", ed), ("RE install", live)):
        k3, far, new3, iso = survey(nm, b, stock)
        if nm != "STOCK":
            # far links: endpoints
            ends = sorted(set(i for p in far for i in p))
            print(f"   cells on far links: {len(ends)}; of them touching another kind3 cell: {sum(1 for i in ends if touching3(b, i) > 0)}")
            for i, j in far[:12]:
                ri, rj = rec(b, i), rec(b, j)
                xi, yi, zi = struct.unpack_from('<fff', ri, 4); xj, yj, zj = struct.unpack_from('<fff', rj, 4)
                d = ((xi-xj)**2 + (zi-zj)**2) ** .5
                print(f"     far link {i}({i%N},{i//N}) -> {j}({j%N},{j//N}) {d:.1f} m  +21 {ri[0x21]} +22 {ri[0x22]} wp {b[CELLS*REC+i]} touch {touching3(b,i)}/{touching3(b,j)}")
