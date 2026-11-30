import re
src = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"
for name in ("roadmesh.rs", "junction.rs"):
    p = src + "\\" + name
    t = open(p, encoding="utf-8", newline="").read()
    for m in re.finditer(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", t):
        print(name, m.start(), repr(t[m.start()-40:m.start()+60]))
    t = t.replace("\x0cew,", "`few`,").replace("of \x0cew found", "of `few` found")
    t = t.replace("\x07fter has and \x08efore had not", "`after` has and `before` had not")
    open(p, "w", encoding="utf-8", newline="").write(t)
    print(name, "left:", len(re.findall(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", t)))
