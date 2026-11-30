import sys, os, re
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
import common as C
m = C.pmap(C.RE, "Objects")
for k, v in m.items():
    if "vehic" in k.lower() and k.lower().endswith(".obj"):
        t = bytes(b ^ 0x80 for b in v).decode("latin1")
        lines = [l for l in t.splitlines() if re.search(r"(?i)susp|wheel|radius|rest|travel|clear", l)]
        print("==", k)
        for l in lines[:20]:
            print("   ", l.strip())
        break
