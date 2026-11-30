import sys
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
for d in (ST, ED):
    m = pmap(d, "Textures")
    for k in sorted(m):
        kl = k.lower()
        if any(w in kl for w in ("road", "sector", "sidewalk", "street", "landscape")): print(d[-30:], k, len(m[k]), m[k][:4])
