import sys, struct, pickle, os, io
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
from mesh import parse, placed_look, placed_mix
HERE=os.path.dirname(os.path.abspath(__file__))
_cache={}
def world(which):
    if which in _cache: return _cache[which]
    pk=os.path.join(HERE,f"world_{which}.pkl")
    if os.path.exists(pk):
        _cache[which]=pickle.load(open(pk,"rb")); return _cache[which]
    d={"ST":ST,"ED":ED}[which]
    m=pmap(d,"World")
    out={"roads":{}, "sect":{}, "walk":{}, "gr":m["Data/Landscape/GlobalRoute.dat"] if "Data/Landscape/GlobalRoute.dat" in m else None}
    for n,b in m.items():
        if not n.startswith("Data/Landscape/") or n.count('/')!=3: continue
        _,_,part,f=n.split('/')
        k={"Roads.msh":"roads","RoadsSectoring.msh":"sect","SideWalks.msh":"walk"}.get(f)
        if k: out[k][part]=parse(b)
    for n in m:
        if 'GlobalRoute' in n: out['grname']=n; out['gr']=m[n]
        if 'AltitudeMap' in n: out['alt']=m[n]
    pickle.dump(out,open(pk,"wb")); _cache[which]=out; return out
def gr_cell(gr,i):
    o=i*48; return gr[o:o+48]
