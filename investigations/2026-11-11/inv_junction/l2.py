import sys, io
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from common import *
from PIL import Image
S = r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_junction"
m = pmap(ST, "Textures")
e = pmap(ED, "Textures")
for k, src in [("Roads01.jpg", m), ("Roads02.jpg", m), ("Sectoring.dds", m), ("SideWalks.jpg", m)]:
    key = [x for x in src if x.endswith(k)][0]
    b = src[key]
    open(os.path.join(S, k), "wb").write(b)
    if k.endswith(".dds"):
        print(k, "hdr h,w", struct.unpack_from("<II", b, 12), "mips", struct.unpack_from("<I", b, 28), "fourcc", b[84:88], "pf flags", hex(struct.unpack_from("<I", b, 80)[0]), "bits", struct.unpack_from("<I", b, 88))
    im = Image.open(io.BytesIO(b)); im.load()
    print(k, im.size, im.mode)
    im.save(os.path.join(S, k + ".png"))
for tag, src in (("fac", m), ("ed", e)):
    key = [x for x in src if x.endswith("RoadsAlpha.jpg")][0]
    im = Image.open(io.BytesIO(src[key])); im.load(); print(tag, im.size, im.mode)
    im.save(os.path.join(S, "RoadsAlpha_" + tag + ".png"))
