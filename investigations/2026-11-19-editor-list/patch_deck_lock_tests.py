r"""patch_deck_lock_tests.py (2026-11-20): the roadmesh tests after LandChange.fixed took (x, y, z)."""
import re

p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\roadmesh.rs"
s = open(p, encoding="utf-8").read()
# mod follow: none = the road builder's 2-argument 'no gap'; on_no_deck = LandChange's 3-argument 'no deck'
a = "    fn none(_: f32, _: f32, _: f32) -> bool {\n        false\n    }\n"
assert s.count(a) == 1
s = s.replace(a, "    fn none(_: f32, _: f32) -> bool {\n        false\n    }\n\n    fn on_no_deck(_: f32, _: f32, _: f32) -> bool {\n        false\n    }\n")
n0 = s.count(", &none))")
s = s.replace(", &none))", ", &on_no_deck))")
n1 = s.count(", DRY, &none);")
s = s.replace(", DRY, &none);", ", DRY, &on_no_deck);")
a = "let c = LandChange { old: &a, new: &b, water: DRY, fixed: &none, area };"
assert s.count(a) == 1
s = s.replace(a, "let c = LandChange { old: &a, new: &b, water: DRY, fixed: &on_no_deck, area };")
a = "        let deck = |x: f32, _: f32| x > 50.0;"
assert s.count(a) == 1
s = s.replace(a, "        let deck = |x: f32, _: f32, _: f32| x > 50.0;")
# the road builder test module (line ~3305): back to 2 arguments. Two lets: the first feeds a LandChange (keeps 3), the second
# feeds road() (back to 2)
a = "        let none = |_: f32, _: f32, _: f32| false;\n"
assert s.count(a) == 2
first = s.index(a)
assert "LandChange" in s[first:first + 200]
second = s.index(a, first + 1)
assert "LandChange" not in s[second:second + 300]
s = s[:second] + "        let none = |_: f32, _: f32| false;\n" + s[second + len(a):]
open(p, "w", encoding="utf-8").write(s)
print("ok", n0, n1)
