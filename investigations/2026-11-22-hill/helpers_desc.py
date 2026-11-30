"""helpers_desc.py - the panel's own words for every saved extra that could be a driving helper"""
import re

src = open(r"D:\Projects Overflow\City Racing Work\crpanel.py", encoding="utf-8").read()
for key in ("revboost", "nodamage", "racergod", "racereset", "kerbs", "awdfix", "airwheels", "realcar", "drivetrain",
            "aigears", "gravity", "policedmg", "evade", "objup"):
    m = re.search(r'"' + key + r'":\s*\(\s*"([^"]*)",\s*"([^"]*)"', src)
    print(f"{key:10s} " + (f"{m.group(1)} -- {m.group(2)}" if m else "?"))
