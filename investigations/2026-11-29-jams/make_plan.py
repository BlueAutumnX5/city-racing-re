r"""make_plan.py - plan_src.html + the two jam pictures -> PLAN.html (pictures embedded, one file to open anywhere)"""
import base64
import os

HERE = os.path.dirname(os.path.abspath(__file__))
src = open(os.path.join(HERE, "plan_src.html"), encoding="utf-8").read()
for tag, name in (("{{IMG1}}", "jam_435s.png"), ("{{IMG2}}", "jam_1200s.png")):
    data = base64.b64encode(open(os.path.join(HERE, name), "rb").read()).decode()
    src = src.replace(tag, "data:image/png;base64," + data)
assert "{{" not in src
open(os.path.join(HERE, "PLAN.html"), "w", encoding="utf-8").write(src)
print(f"PLAN.html {len(src)} bytes")
