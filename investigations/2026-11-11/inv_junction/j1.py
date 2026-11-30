import sys
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
import crpak
e,_=crpak.read_index(ST+r"\Textures.hdr")
for n,s,o in e:
    l=n.lower()
    if 'road' in l or 'sector' in l or 'sidewalk' in l or 'dirt' in l: print(n,s)
