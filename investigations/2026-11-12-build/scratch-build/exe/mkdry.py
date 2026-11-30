import json
import sys

src = r"D:\Projects Overflow\City Racing Work\crpanel_apply.json"
out = r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\build\exe"
cfg = json.load(open(src))
p = dict(cfg, dry_run=True)
json.dump(p, open(out + r"\dry_player.json", "w"), indent=2)
n = dict(cfg, dry_run=True, race="fix", extras=cfg["extras"] + ["tallland", "linkpath", "objup"])
json.dump(n, open(out + r"\dry_new.json", "w"), indent=2)
print("player extras:", len(cfg["extras"]), "race", cfg["race"], "dry_run", cfg["dry_run"])
