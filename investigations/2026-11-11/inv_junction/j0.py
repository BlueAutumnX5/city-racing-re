import sys
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
import crpak
e,_=crpak.read_index(ST+r"\World.hdr")
names=[n for n,s,o in e]
print(len(names))
for n in names:
    if '11_16' in n or not n.startswith('Landscape'): print(n)
