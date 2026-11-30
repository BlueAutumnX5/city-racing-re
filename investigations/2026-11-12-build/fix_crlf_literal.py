p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\bridge.rs"
t = open(p, "rb").read()
bad = b"c == b'" + bytes([13]) + b"' || c == b'" + bytes([10]) + b"')?;"
good = b"c == b'" + bytes([92, 114]) + b"' || c == b'" + bytes([92, 110]) + b"')?;"
print(t.count(bad))
t = t.replace(bad, good)
open(p, "wb").write(t)
i = t.find(b"let end = sp + rest[sp..]")
print(t[i:i + 80])
# the test strings written the same way
for k in (b"Data/A.msh", b"X.msh"):
    j = t.find(k)
    print(t[j:j + 60])
