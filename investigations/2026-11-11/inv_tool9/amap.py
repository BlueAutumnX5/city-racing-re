"""READ-ONLY: ASCII map of a region. # stock kind3, o new kind3 (link-linked), x new kind3 with 0 links, F far-link end,
. kind 2 road surface, : kind 4, digits = link count of new cells if requested."""
import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_tool9")
from scan import load, links, rec, adj, N, REC, CELLS
import worldlayer as wl

c0, c1, r0, r1 = map(int, sys.argv[1:5])
mode = sys.argv[5] if len(sys.argv) > 5 else "sym"
stock = load(wl.STOCK_DATA); ed = load(wl.EDITOR_DATA)
far = set()
for i in range(CELLS):
    if ed[i*REC] == 3:
        for j in links(ed, i):
            if not adj(i, j): far.add(i)
print("     " + "".join(str((c // 10) % 10) if c % 10 == 0 else " " for c in range(c0, c1 + 1)))
for r in range(r0, r1 + 1):
    s = ""
    for c in range(c0, c1 + 1):
        i = r * N + c; k = ed[i*REC]; ks = stock[i*REC]
        if k == 3:
            if ks == 3 and rec(ed, i) == rec(stock, i): ch = "#"
            elif i in far: ch = "F"
            elif mode == "deg": ch = str(len(links(ed, i)))
            elif mode == "lane": ch = "d" if rec(ed, i)[0x22] < 48 else ("c" if rec(ed, i)[0x22] >= 80 else "m")
            else: ch = "o" if links(ed, i) else "x"
            if ks == 3 and ch != "#": ch = ch.upper() if ch.isalpha() else "*"
        elif k == 4: ch = ":"
        elif k == 2: ch = "."
        else: ch = " "
        s += ch
    print(f"{r:4d} {s}")
