import sys, io
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
from PIL import Image
m=pmap(ST,"Textures")
for n in ["Data/Landscape/RoadsAlpha.jpg","Data/Landscape/Surfaces/Roads01.jpg","Data/Landscape/Surfaces/Roads02.jpg","Data/Landscape/Surfaces/Sectoring.dds","Data/Landscape/Surfaces/SideWalks.jpg"]:
    b=m[n]; open("tex_"+n.split('/')[-1],"wb").write(b)
    try:
        im=Image.open(io.BytesIO(b)); print(n, im.format, im.size, im.mode)
        im.save("tex_"+n.split('/')[-1]+".png")
    except Exception as ex: print(n, 'ERR', ex, b[:128].hex())
