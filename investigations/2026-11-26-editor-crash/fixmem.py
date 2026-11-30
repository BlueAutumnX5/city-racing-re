r"""fixmem.py - one-off: repair the crash-note path in the World Editor memory (an octal escape ate "\202")."""
p = r"C:\Users\USER\.claude\projects\C--Program-Files--x86--GameTop-com-City-Racing-RE\memory\city-racing-world-editor.md"
s = open(p, encoding="utf-8").read()
bad = "investigations\x826-11-26-editor-crash"
good = "investigations\\2026-11-26-editor-crash"
print("found", s.count(bad))
s = s.replace(bad, good)
open(p, "w", encoding="utf-8").write(s)
print("now", s.count(good))
