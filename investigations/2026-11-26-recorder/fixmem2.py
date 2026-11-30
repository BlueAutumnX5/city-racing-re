r"""fixmem2.py - one-off: the recorder memory's backup path lost "\202" to an octal escape (\x82)."""
p = r"C:\Users\USER\.claude\projects\C--Program-Files--x86--GameTop-com-City-Racing-RE\memory\city-racing-play-recorder.md"
s = open(p, encoding="utf-8").read()
bad = "investigations\x826-11-26-recorder"
print("found", s.count(bad))
s = s.replace(bad, "investigations\\2026-11-26-recorder")
open(p, "w", encoding="utf-8").write(s)
print("fixed", s.count("investigations\\2026-11-26-recorder"))
