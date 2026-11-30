"""rea_site2b.py - pseudo code of 0x432b40 (2nd divide-by-degree) and its callers + callers of 0x43df30 (REA direct client)."""
import json, os, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\re-tools")
import reaclient
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "rea")
c = reaclient.Client()
c.send("initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "reaclient", "version": "1"}})
c.send("notifications/initialized", notify=True)
c.call("open_binary", path=reaclient.TARGET)
def nr(t):
    try: return json.loads(t)["normalized_result"]
    except Exception: return t
print(nr(c.call("procedure_pseudo_code", procedure="0x00432b40")))
for p in ("0x00432b40", "0x0043df30"):
    r = nr(c.call("procedure_callers", procedure=p))
    print("CALLERS", p, json.dumps(r)[:1500])
c.p.kill()
