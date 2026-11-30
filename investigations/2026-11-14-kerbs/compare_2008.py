"""2008 original (Media Contact, D:\Projects Overflow\City Racing 2008) vs the stock GameTop 2011 copy: every archive
entry, same / changed / only in one. READ ONLY. Output: compare_2008.txt"""
import hashlib, os, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak
OLD = r"D:\Projects Overflow\City Racing 2008\Data"
NEW = r"C:\Program Files (x86)\GameTop.com\City Racing\Data"
out = []
for arc in ("Objects", "Textures", "World", "SD"):
    eo, _, po, _ = crpak.load_archive(OLD, arc)
    en, _, pn, _ = crpak.load_archive(NEW, arc)
    a = {n: p for (n, _, _), p in zip(eo, po)}
    b = {n: p for (n, _, _), p in zip(en, pn)}
    same = [n for n in a if n in b and a[n] == b[n]]
    changed = sorted(n for n in a if n in b and a[n] != b[n])
    only08 = sorted(n for n in a if n not in b)
    only11 = sorted(n for n in b if n not in a)
    out.append(f"== {arc}: {len(a)} entries in 2008, {len(b)} in 2011; same {len(same)}, changed {len(changed)}, "
               f"only 2008 {len(only08)}, only 2011 {len(only11)}")
    for tag, lst in (("CHANGED", changed), ("ONLY 2008", only08), ("ONLY 2011", only11)):
        for n in lst:
            sz = (len(a[n]) if n in a else 0, len(b[n]) if n in b else 0)
            out.append(f"   {tag:<9} {n}  ({sz[0]} -> {sz[1]} bytes)")
txt = "\n".join(out)
open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "compare_2008.txt"), "w", encoding="utf-8").write(txt)
print(txt)
