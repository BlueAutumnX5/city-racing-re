import io

p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\objfile.rs"
t = open(p, "rb").read()
bad = b'0.500000,0.866025,0.000000\r\n"), "{t}");'
if bad not in t:
    bad = b'0.500000,0.866025,0.000000\n"), "{t}");'
assert t.count(bad) == 1
t = t.replace(bad, b'0.500000,0.866025,0.000000' + bytes([92, 114, 92, 110]) + b'"), "{t}");')
open(p, "wb").write(t)
print("objfile fixed")

p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\bridge.rs"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")
a = """            // the bounds hold every scaled vertex
            for (i, &(at, nv, _, _)) in l.slots.iter().enumerate().take(l.bounds) {
                let g = BOUNDS_AT + i * BOUNDS;
                for j in 0..nv {
                    let v = at + j * VERTEX;
                    for k in 0..3 {
                        let x = f(&big, v + k * 4);
                        assert!(x >= f(&big, g + k * 4) - 1e-3 && x <= f(&big, g + 12 + k * 4) + 1e-3, "{name}: bounds");
                    }
                }
            }
"""
b = """            // the bounds (min, max, centre) scale with the mesh: shipped bounds are not always tight, so they are scaled, not rebuilt
            let s = [2.0f32, 0.5, 1.5];
            for i in 0..l.bounds {
                let g = BOUNDS_AT + i * BOUNDS;
                for q in 0..9 {
                    let (x, y) = (f(&b, g + q * 4) * s[q % 3], f(&big, g + q * 4));
                    assert!((x - y).abs() <= 1e-3 * x.abs().max(1.0), "{name}: bound {i}.{q}");
                }
            }
"""
assert t.count(a) == 1
t = t.replace(a, b)
# the description test string: CR LF that a heredoc turned into real line breaks
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
raw = open(p, "rb").read()
i = raw.find(b'let t = b"Mesh File Name:')
j = raw.find(b'Engine Sound ID:                0', raw.find(b'X_P2.msh\\r\\n') if b'X_P2.msh\\r\\n' in raw else i)
seg_start = i
seg_end = raw.find(b'\n    }\n', i) if b'\n    }\n' in raw[i:] else raw.find(b'\r\n    }\r\n', i)
print(raw[seg_start:seg_start + 300])
