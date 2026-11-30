"""one-off (run 4): linkpathcheck's 0x0042d850 rule. A query from a kind-1 cell UNDER a factory overpass (kind 3 box
11-22 m above) is the contract's intended change, whatever the query's class; an unexplained difference is one where
the factory box was within 10 m in y, or the linkpath box is NOT within 10 m. Adds --part=N (the lookup only)."""
p = r"D:\Projects Overflow\City Racing Work\linkpathcheck.py"
s = open(p, encoding="utf-8", newline="").read()
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(a, b):
    global s
    assert s.count(a) == 1, a
    s = s.replace(a, b)


rep("""            fy = struct.unpack("<3f", ra[1])[1] if ra[0] else None
            bad.append((cls, q, ra[0], fy))""",
    """            fy = struct.unpack("<3f", ra[1])[1] if ra[0] else None
            ly = struct.unpack("<3f", rb[1])[1] if rb[0] else None
            bad.append((cls, q, ra[0], fy, ly))""")
rep("""        ok_road = same["road"][0] == same["road"][1]
        # a land query may sit under / over a box more than 10 m away in y (a bridge deck over the ground): there the
        # lookup now prefers a box on the query's own level - the intended change. Every difference must be that case.
        intended = all(cls == "land" and fy is not None and abs(fy - q[1]) > 10.0 for cls, q, fa, fy in bad)
        check(ok_road and intended,""",
    """        # a query may sit under / over a box more than 10 m away in y (a bridge deck over the ground; on the factory
        # map also a kind-1 pavement cell under an overpass, kinds 1..4): there the lookup now takes a box on the
        # query's own level - the intended change. Every difference must be exactly that case.
        def why(b):
            cls, q, fa, fy, ly = b
            return fy is not None and abs(fy - q[1]) > 10.0 and (ly is None or abs(ly - q[1]) <= 10.0)
        intended = all(why(b) for b in bad)
        check(intended,""")
rep("""              + (f"  UNEXPLAINED: {[b for b in bad if not (b[0] == 'land' and b[3] is not None and abs(b[3] - b[1][1]) > 10)][:3]}\"""",
    """              + (f"  UNEXPLAINED: {[b for b in bad if not why(b)][:3]}\"""")
rep("""    if "A" in parts:
        part_a(n_a, n_q)""",
    """    if "A" in parts or "N" in parts:
        part_a(n_a, n_q, astar="A" in parts)""")
rep("""def part_a(n_a, n_q):""", """def part_a(n_a, n_q, astar=True):""")
rep("""    jobs += [(FACTORY_DATA, "factory", "link", 3, 3, n_a // 3, 3000, 0x40)]
""", """    jobs += [(FACTORY_DATA, "factory", "link", 3, 3, n_a // 3, 3000, 0x40)]
    if not astar:                                  # --part=N: the nearest-box lookup only
        jobs = []
""")
rep("""    linkpathcheck.py [--quick] [--part=ABC]""", """    linkpathcheck.py [--quick] [--part=ABC|N]""")
open(p, "w", encoding="utf-8", newline="").write(s.replace("\n", nl))
print("patched")
