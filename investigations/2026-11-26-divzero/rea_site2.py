"""rea_site2.py - which function holds the 2nd divide-by-degree (0x432b92), its pseudo code and callers (REA direct client)."""
import json, os, sys, time
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\re-tools")
import reaclient
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "rea")
c = reaclient.Client()
c.send("initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "reaclient", "version": "1"}})
c.send("notifications/initialized", notify=True)
print(c.call("open_binary", path=reaclient.TARGET)[:120], flush=True)
t = time.time()
r = c.call("resolve_containing_procedure", address="0x00432b92")
print("containing:", r[:600], f"({time.time()-t:.0f} s)", flush=True)
for addr in ("0x00432b92",):
    pass
try:
    j = json.loads(r); nr = j.get("normalized_result") or j.get("result", {}).get("normalized_result")
except Exception:
    nr = None
print("nr:", str(nr)[:300])
