import sys; sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak, racemod
for d in (r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data", r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"):
    for arc in ("World", "Objects"):
        try:
            e,_,p,_ = crpak.load_archive(d, arc)
        except Exception as ex:
            print(arc, ex); continue
        for (n,_,_),pl in zip(e,p):
            if "bject" in n and n.endswith(".obj"):
                print(d[-30:], arc, n, len(pl))
exe=open(racemod.BACKUP,"rb").read()
for va in (0x569408,0x569400,0x5693f8,0x5693ec):
    print(hex(va), racemod.read_at(exe, va, 12))
