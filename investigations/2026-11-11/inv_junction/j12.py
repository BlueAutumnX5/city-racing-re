from opac import *
W=world("ED")
op,ex=opacity(W,902.3,812.1,half=12,px=0.1)
n=op.shape[0]
def at(x,z):
    c=int((x-(902.3-12))/0.1); r=int(((812.1+12)-z)/0.1); return op[r,c]
# along stroke1 direction (2.6,2.9) normalized, sample through the joint
import math
d=(2.6,2.9); L=math.hypot(*d); d=(d[0]/L,d[1]/L); nrm=(d[1],-d[0])
print('along centreline (m from joint): opacity')
for s in [-8,-6,-4,-3,-2,-1,-0.5,0,0.5,1,2,3,4,6,8]:
    print(f'  {s:5.1f}: {at(902.3+d[0]*s,812.1+d[1]*s):.3f}')
print('across the joint row (offset from crown):')
for o in [-7,-5,-3,-1,0,1,3,5,7]:
    print(f'  {o:4d}: {at(902.3+nrm[0]*o,812.1+nrm[1]*o):.3f}')
# area below 0.5 within 9 m of joint
yy,xx=np.mgrid[0:n,0:n]; X=902.3-12+(xx+.5)*.1; Z=812.1+12-(yy+.5)*.1
near=(X-902.3)**2+(Z-812.1)**2<=7**2
print('within 7 m of joint: area op<0.25 %.1f m2, op<0.5 %.1f m2, op<0.9 %.1f m2 of %.1f'%(((op<.25)&near).sum()*.01,((op<.5)&near).sum()*.01,((op<.9)&near).sum()*.01,near.sum()*.01))
from PIL import Image
Image.fromarray((op*255).astype(np.uint8)).resize((480,480)).save('op_joint_902_812.png')
