import sys
import time
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import linkpathcheck as L

route, way, _ = L.world(L.FACTORY_DATA)
F, K = L.Game(L.SETS["factory"], route, way), L.Game(L.SETS["link"], route, way)
for q in ((495, 345, 56, 401), (48, 170, 485, 292)):
    t = time.time()
    a = F.astar(*q, 1, 4)
    t1 = time.time()
    b = K.astar(*q, 1, 4)
    print(q, "factory", a[:2], f"{t1 - t:.1f}s", "link", b[:2], f"{time.time() - t1:.1f}s", "identical" if a == b else "DIFFERENT")
