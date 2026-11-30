"""READ-ONLY: adjacency components (what A* 0x42d260 sees) vs link components (what the link walker sees)."""
import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_tool9")
from scan import load, links, rec, adj, touching3, N, REC, CELLS
import worldlayer as wl
from collections import Counter

def comps(b, use_links):
    k3 = set(i for i in range(CELLS) if b[i*REC] == 3)
    lab = {}
    n = 0
    for s in k3:
        if s in lab: continue
        n += 1; lab[s] = n; st = [s]
        while st:
            i = st.pop()
            if use_links:
                nb = links(b, i)
            else:
                c, r = i % N, i // N
                nb = [y*N+x for y in (r-1, r, r+1) for x in (c-1, c, c+1) if (x, y) != (c, r) and 0 <= x < N and 0 <= y < N]
            for j in nb:
                if j in k3 and j not in lab:
                    lab[j] = n; st.append(j)
    return lab

if __name__ == "__main__":
    stock = load(wl.STOCK_DATA)
    ed = load(wl.EDITOR_DATA)
    for nm, b in (("STOCK", stock), ("EDITOR", ed)):
        A = comps(b, False); L = comps(b, True)
        ca, cl = Counter(A.values()), Counter(L.values())
        print(nm, "adjacency comps", len(ca), "largest", ca.most_common(3), "| link comps", len(cl), "largest", cl.most_common(3))
        if nm == "EDITOR":
            bigA = ca.most_common(1)[0][0]; bigL = cl.most_common(1)[0][0]
            cut = [i for i in A if L[i] == bigL and A[i] != bigA]
            g = Counter(A[i] for i in cut)
            print(" cells in the main LINK network but NOT in the main ADJACENCY network:", len(cut))
            for comp, cnt in g.most_common():
                cells = [i for i in cut if A[i] == comp]
                cs = [i % N for i in cells]; rs = [i // N for i in cells]
                xs = [-1198 + 4*c for c in cs]; zs = [1198 - 4*r for r in rs]
                new = sum(1 for i in cells if stock[i*REC] != 3)
                lanes = Counter(rec(b, i)[0x22] for i in cells).most_common(3)
                print(f"   adj-island {comp}: {cnt} cells ({new} new) cols {min(cs)}..{max(cs)} rows {min(rs)}..{max(rs)}  X {min(xs)}..{max(xs)} Z {min(zs)}..{max(zs)} lanes {lanes}")
            # small link components that contain new cells
            for comp, cnt in cl.most_common():
                if comp == bigL: continue
                cells = [i for i in L if L[i] == comp]
                new = sum(1 for i in cells if stock[i*REC] != 3)
                if new:
                    cs = [i % N for i in cells]; rs = [i // N for i in cells]
                    print(f"   separate LINK comp {comp}: {cnt} cells ({new} new) cols {min(cs)}..{max(cs)} rows {min(rs)}..{max(rs)}")
            # new-cell groups (adjacency over new cells) for an overview
            newset = [i for i in A if stock[i*REC] != 3]
            gA = Counter(A[i] for i in newset)
            print(" new cells by adjacency comp:", [(c, n, "main" if c == bigA else "island") for c, n in gA.most_common(20)])
