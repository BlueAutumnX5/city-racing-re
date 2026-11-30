from s6_routes import *
import math

print("\n######## s10")
def hexrec(g, i):
    b = rec(g, i)
    return " ".join(b[k:k + 4].hex() for k in range(0, 48, 4))
for label, (c, r) in [("far-linked deck box (tool 9 link)", (560, 124)), ("far-linked deck box", (559, 143)), ("far-linked 11_11 box", (355, 327)),
                      ("far-linked 11_11 box", (354, 329)), ("far-linked 11_11 box", (345, 343)),
                      ("isolated deg-0 box", (560, 163)), ("isolated deg-0 box", (517, 514)), ("deg-1 lone box", (242, 556)), ("deg-1 lone box", (492, 65)),
                      ("road-tool deck box", (561, 110)), ("road-tool deck box Type_05", (87, 580)), ("road-tool deck box Type_04", (530, 92)),
                      ("road-tool ground box (dirt)", (541, 210)), ("shipped box beside open end", (541, 211)), ("factory box rewritten", (356, 326))]:
    i = r * 600 + c
    d = dec(rec(gr_e, i))
    print(f"{label} {(c, r)} kind {d['kind']} x {d['x']:.3f} y {d['y']:.3f} z {d['z']:.3f} deg {d['deg']} +21 {d['way']} +22 {d['lane']} +23 {d['b23']} links {[ (j % 600, j // 600) for j in d['links']]} centre-offset {math.hypot(d['x']-cx(c), d['z']-cz(r)):.2f}")
    print("   editor :", hexrec(gr_e, i))
    print("   factory:", hexrec(gr_f, i))
# deg-0 / deg-1 new boxes list
new = [i for i in range(CELLS) if gr_e[i * REC] == 3 and gr_f[i * REC] != 3]
for i in new:
    d = dec(rec(gr_e, i))
    if d["deg"] <= 1 or d["deg"] >= 3:
        print(f"new box deg {d['deg']}: {(i % 600, i // 600)} ({d['x']:.1f},{d['y']:.2f},{d['z']:.1f}) lane {d['lane']} links {[(j % 600, j // 600) for j in d['links']]}")
# WayPointsMap at new boxes
print("WP at new kind-3 boxes:", Counter(wp_e[i] for i in new).most_common(3))
print("WP changed where kind is not 3:", Counter((gr_e[i * REC], wp_f[i], wp_e[i]) for i in range(CELLS) if wp_e[i] != wp_f[i] and gr_e[i * REC] != 3).most_common(8))
# kind 2 / 4 transitions detail
for i in range(CELLS):
    a, b = gr_f[i * REC], gr_e[i * REC]
    if a != b and b != 3:
        pass
trans = Counter()
for i in range(CELLS):
    a, b = gr_f[i * REC], gr_e[i * REC]
    if (a, b) in ((4, 2), (1, 2), (0, 2), (2, 2), (4, 4)) and rec(gr_f, i) != rec(gr_e, i):
        x, z = cx(i % 600), cz(i // 600)
        trans[((a, b), f"{int((x + 1200)//120):02d}_{int((1200 - z)//120):02d}")] += 1
print("non-kind-3 changes by part:", sorted(trans.items()))
