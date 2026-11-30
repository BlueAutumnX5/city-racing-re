from render import *
W=world("ST")
rows=pickle.load(open('junc_clusters.pkl','rb'))
# all sectoring vertices
SV=[]
for part,(V,T) in W['sect'].items():
    for p,n,col,uv0,uv1 in V: SV.append((p[0],p[2],uv0[0],col>>24))
SV=np.array(SV,np.float32)
# all shipped road crown vertices: for half-width estimate
d_white=[];d_yel=[]; nolines=0
for cnt,deg,x,z,lane in rows:
    dd=np.hypot(SV[:,0]-x,SV[:,1]-z)
    near=dd<40
    if not near.any(): nolines+=1; continue
    w=(SV[:,2]<0.5)&near; y=(SV[:,2]>0.5)&near
    if w.any(): d_white.append(dd[w].min())
    if y.any(): d_yel.append(dd[y].min())
d_white=np.array(d_white); d_yel=np.array(d_yel)
print('junction clusters',len(rows),'with no paint within 40 m',nolines)
print('nearest WHITE paint vertex to junction centre: n=%d p10 %.1f median %.1f p90 %.1f min %.1f'%(len(d_white),*np.percentile(d_white,[10,50,90]),d_white.min()))
print('nearest YELLOW paint vertex: n=%d p10 %.1f median %.1f p90 %.1f min %.1f'%(len(d_yel),*np.percentile(d_yel,[10,50,90]),d_yel.min()))
print('hist white', np.histogram(d_white,bins=[0,4,8,10,12,14,16,20,30,40])[0])
# paint end alpha: are the last paint vertices faded? look at sectoring vertices alpha distribution near junctions (<20m) vs all
na=SV[:,3]
print('sect alpha==0 count', int((na==0).sum()), 'of', len(na))
