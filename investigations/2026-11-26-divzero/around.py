"""around.py - 7x7 kind/degree map around each dead cell, live vs stock (read-only)."""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(HERE, "..", ".."))
import assets, trafficmod
live = trafficmod.load(assets.LIVE, trafficmod.ROUTE); stock = trafficmod.load(assets.STOCK, trafficmod.ROUTE)
def cell(b, c, r):
    if not (0 <= c < 600 and 0 <= r < 600): return "  ##"
    o = (r*600+c)*48; return f" {b[o]}/{b[o+0x20]}"
for (c0, r0) in ((560,163),(517,514),(91,597)):
    print(f"--- around col {c0} row {r0}   (kind/degree)        LIVE | STOCK")
    for r in range(r0-3, r0+4):
        print("".join(cell(live,c,r) for c in range(c0-3,c0+4)), "  |", "".join(cell(stock,c,r) for c in range(c0-3,c0+4)), "  <" if r==r0 else "")
