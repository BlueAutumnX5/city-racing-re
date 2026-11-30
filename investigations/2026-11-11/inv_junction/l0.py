import sys
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
m = pmap(ST, "World")
ks = sorted(m)
print(len(ks))
for k in ks:
    if "11_10" in k or "Landscape/09_09" in k: print(k, len(m[k]))
import collections
print(collections.Counter(k.rsplit("/",1)[-1] for k in ks).most_common(20))
