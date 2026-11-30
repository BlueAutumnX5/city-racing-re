import sys, os, glob
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
import common as C
for lab, d in (("RE", C.RE), ("ED", C.ED), ("ST", C.ST)):
    for arc in [os.path.basename(p)[:-4] for p in glob.glob(os.path.join(d, "*.hdr"))]:
        m = C.pmap(d, arc)
        for k in m:
            kk = k.replace("\\", "/").lower()
            if "landscape" in kk and kk.count("/") <= 2:
                v = m[k]
                print(lab, arc, k, len(v), C.sha(v))
                if "landscapedata" in kk:
                    print(repr(v[:200]))
                    print(repr(bytes(b ^ 0x80 for b in v[:200])))
    for p in glob.glob(os.path.join(d, "Landscape", "*")):
        print(lab, "loose", p)
