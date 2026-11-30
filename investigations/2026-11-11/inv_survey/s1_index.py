from common import *

for arc in ("World", "Objects", "Textures"):
    st, ed, re_ = pmap(ST, arc), pmap(ED, arc), pmap(RE, arc)
    print(f"== {arc}: factory {len(st)} editor {len(ed)} RE {len(re_)}")
    names = sorted(set(st) | set(ed) | set(re_), key=str.lower)
    for n in names:
        a, b, c = st.get(n), ed.get(n), re_.get(n)
        if a == b == c:
            continue
        tag = []
        tag.append("F:" + ("-" if a is None else f"{len(a)}"))
        tag.append("E:" + ("-" if b is None else ("=F" if b == a else f"{len(b)} {sha(b)}")))
        tag.append("RE:" + ("-" if c is None else ("=E" if c == b else ("=F" if c == a else f"{len(c)} {sha(c)}"))))
        print("  ", n, " | ".join(tag))
