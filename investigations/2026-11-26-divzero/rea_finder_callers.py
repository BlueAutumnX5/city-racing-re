"""rea_finder_callers.py - every caller of the nearest-cell finder 0x42c5d0: pseudo code, to see how each uses the
cell's links (+0x10..) and link count (+0x20) when a cell has none (REA direct client)."""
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
callers = nr(c.call("procedure_callers", procedure="0x0042c5d0"))
print("CALLERS", callers, flush=True)
for p in callers if isinstance(callers, list) else []:
    p = p if isinstance(p, str) else p.get("address")
    txt = nr(c.call("procedure_pseudo_code", procedure=p))
    open(os.path.join(OUT, f"finder_caller_{p}.c"), "w", encoding="utf-8").write(txt if isinstance(txt, str) else json.dumps(txt))
    print(p, len(str(txt)), flush=True)
c.p.kill()
