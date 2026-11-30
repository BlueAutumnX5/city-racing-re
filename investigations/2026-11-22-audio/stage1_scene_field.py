"""stage1_scene_field.py - Stage 1 mechanical edit: every one-line `Scene { boxes: ... }` literal in the echo files gets
`, tri: None` before its closing brace. Prints each change; refuses a line it cannot place exactly."""
import re
import sys

SRC = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src"
files = ["echo.rs", "echo_proto.rs", "echo_worker_tests.rs", "echo_scene_tests.rs"]
total = 0
for fn in files:
    p = SRC + "\\" + fn
    text = open(p, encoding="utf-8").read()
    out = []
    for no, line in enumerate(text.split("\n"), 1):
        if "Scene { boxes:" in line and "tri:" not in line:
            m = re.search(r"Scene \{ boxes:.*?height(: [^}]+?)? \}", line)
            if not m:
                sys.exit(f"{fn}:{no}: cannot place: {line.strip()}")
            lit = m.group(0)
            new = lit[:-2] + ", tri: None }"
            line = line.replace(lit, new, 1)
            print(f"{fn}:{no}: {new}")
            total += 1
        out.append(line)
    open(p, "w", encoding="utf-8", newline="").write("\n".join(out))
print(f"{total} literals")
