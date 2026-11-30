import json

src = r"D:\Projects Overflow\City Racing Work\crpanel_apply.json"
out = r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\build\exe"
cfg = json.load(open(src))
# the player's CURRENT saved settings, as they are (dry)
json.dump(dict(cfg, dry_run=True), open(out + r"\dry_player2.json", "w"), indent=2)
# + all three new extras + the A* fix
ex = cfg["extras"] + [n for n in ("keeplinks", "tallland", "linkpath", "objup") if n not in cfg["extras"]]
json.dump(dict(cfg, dry_run=True, race="fix", extras=ex), open(out + r"\dry_new2.json", "w"), indent=2)
print("player extras:", len(cfg["extras"]), "race", cfg["race"], "dry_run(saved)", cfg["dry_run"],
      "new:", [n for n in ("tallland", "linkpath", "objup") if n in cfg["extras"]])
