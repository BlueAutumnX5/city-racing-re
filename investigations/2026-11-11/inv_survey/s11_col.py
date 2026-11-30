from s6_routes import *
print("\n######## s11")
print("kinds factory/editor, cols 556..563 (x 1026..1054), rows 100..210 (z 798..358); F=factory E=editor; '.'=0 g=1 s=2 R=3 p=4")
sym = {0: ".", 1: "g", 2: "s", 3: "R", 4: "p"}
for r in range(100, 211):
    f = "".join(sym[gr_f[(r*600+c)*REC]] for c in range(554, 566))
    e = "".join(sym[gr_e[(r*600+c)*REC]] for c in range(554, 566))
    mark = " <" if f != e else ""
    print(f"row {r} z {1200-(r+.5)*4:6.1f}  F {f}  E {e}{mark}")
print("\n(4->2) and (4->4) cells:")
for i in range(CELLS):
    a, b = gr_f[i*REC], gr_e[i*REC]
    if a == 4 and rec(gr_f, i) != rec(gr_e, i):
        d0, d1 = dec(rec(gr_f, i)), dec(rec(gr_e, i))
        print(f"  {(i%600, i//600)} kind {a}->{b} x {d1['x']:.1f} y {d0['y']:.2f}->{d1['y']:.2f} z {d1['z']:.1f} deg {d0['deg']}->{d1['deg']} way {d0['way']}->{d1['way']} lane {d0['lane']}->{d1['lane']}")
