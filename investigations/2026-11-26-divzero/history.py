"""history.py - dead driving-line cells (kind 3/4, degree 0) in every backed-up World.pak, oldest first (read-only)."""
import glob, os, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak
ROUTE = "Data/Landscape/GlobalRoute.dat"
for d in sorted(glob.glob(r"D:\Projects Overflow\City Racing Work\backups\**\World.pak", recursive=True), key=os.path.getmtime):
    folder = os.path.dirname(d)
    try:
        e, _, p, _ = crpak.load_archive(folder, "World")
        gr = next(pl for (n, _, _), pl in zip(e, p) if n == ROUTE)
        dead = [(i % 600, i // 600) for i in range(360000) if gr[i*48] in (3, 4) and gr[i*48+0x20] == 0]
        print(os.path.relpath(folder, r"D:\Projects Overflow\City Racing Work\backups"), "dead:", dead)
    except Exception as ex:
        print(folder, "ERR", ex)
