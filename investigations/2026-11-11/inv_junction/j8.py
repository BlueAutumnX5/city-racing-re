import render as R
R.RA="tex_RoadsAlphaED.png"; R.LANDSRC=R.ED
from wire import *
W=world("ED")
spots=[(182,-180),(826,-501),(636,-322),(-66,605),(908,827),(736,1063),(-849,-1054),(-848,-1033),(691,1054),(-68,553),(772,943),(226,-107),(969,356),(-846,-968)]
for x,z in spots:
    nm=f"ed_{x}_{z}.png"; R.render(W,x,z,half=30,out=nm)
    wire(W,x,z,30,nm,f"edw_{x}_{z}.png",layers=("roads","sect"))
print('done')
