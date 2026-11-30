import sys, struct
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from objs import *
import common
W = common.pmap(common.ST, "World")
for n in sorted(W):
    if n.startswith('Data/Static/Bridges/Type') and n.endswith('.msh'):
        b=W[n]; d=deck(b); y=d['y']
        slots,table=layout(b)
        nv=sum(s[2] for s in slots)
        print(f"{n:42s} span {d['z1']-d['z0']:6.1f} half {d['half']:.1f} deck y min {min(y):6.2f} max {max(y):6.2f} ends {y[0]:.2f}/{y[-1]:.2f}  slots {[s[0] for s in slots]} verts {[s[2] for s in slots]}")
