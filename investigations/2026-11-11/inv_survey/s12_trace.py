from s6_routes import *
print("\n######## s12")
def links(i): return dec(rec(gr_e, i))["links"]
def P(i):
    d = dec(rec(gr_e, i)); return f"({i%600},{i//600}) ({d['x']:.0f},{d['y']:.1f},{d['z']:.0f})"
for start in [(541, 210), (84, 91), (86, 597), (507, 426)]:
    i = start[1]*600 + start[0]
    prev = None; path = [i]
    while True:
        nx = [j for j in links(path[-1]) if j != prev]
        if len(links(path[-1])) != 2 and len(path) > 1 or not nx: break
        prev = path[-1]; path.append(nx[0])
        if len(path) > 400 or path[-1] == i: break
    j = path[-1]
    print(f"from {P(i)}: {len(path)} boxes to {P(j)} with {len(links(j))} links; every 20th: {[P(k) for k in path[::20]]}")
    if len(links(j)) >= 3:
        # loop length from the junction
        for first in [k for k in links(j) if k != path[-2]]:
            prev, cur, n = j, first, 1
            while len(links(cur)) == 2 and cur != j and n < 400:
                nx = [k for k in links(cur) if k != prev][0]; prev, cur, n = cur, nx, n + 1
            print(f"   branch via {P(first)}: {n} boxes until {P(cur)} ({len(links(cur))} links)")
