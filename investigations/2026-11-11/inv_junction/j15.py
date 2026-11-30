from opac import *
WS=world("ST")
rows=pickle.load(open('junc_clusters.pkl','rb'))
dirt=[r for r in rows if r[4]<40]
print('dirt junction clusters',len(dirt))
res=[]
for cnt,deg,x,z,lane in dirt:
    op,ex=opacity(WS,x,z,half=10,px=0.2)
    v=op[ex]
    if len(v)==0: continue
    res.append((x,z,(v>0.85).mean(), np.percentile(v,50), np.percentile(v,95)))
res=np.array(res)
print('share of the junction road area with opacity > .85 (double layer): median %.2f, p90 %.2f; median opacity %.3f, p95 %.3f'%(np.median(res[:,2]),np.percentile(res[:,2],90),np.median(res[:,3]),np.median(res[:,4])))
op,ex=opacity(WS,-80.0,-477.6,half=10,px=0.1)
print('X at (-80,-477.6): centre opacity %.3f; opacity values histogram'%op[100,100], np.histogram(op[ex],bins=[0,.5,.7,.75,.8,.85,.9,.95,1.0])[0])
