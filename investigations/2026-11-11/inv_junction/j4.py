from jlib import *
j=pickle.load(open('junc_cells.pkl','rb'))
W=world("ST"); gr=W['gr']
cells={i:(d,p) for i,d,p in j}
seen=set(); cl=[]
for i in cells:
    if i in seen: continue
    st=[i]; seen.add(i); grp=[]
    while st:
        k=st.pop(); grp.append(k); r,c=divmod(k,600)
        for dr in (-1,0,1):
            for dc in (-1,0,1):
                q=(r+dr)*600+c+dc
                if q in cells and q not in seen: seen.add(q); st.append(q)
    cl.append(grp)
print(len(cl))
import collections
# for each cluster: centre, max deg, count, mask (lane byte +0x22 mean)
rows=[]
for g in cl:
    P=np.array([cells[k][1] for k in g]) if False else None
    xs=[cells[k][1][0] for k in g]; zs=[cells[k][1][2] for k in g]
    lane=[gr[k*48+0x22] for k in g]
    rows.append((len(g), max(cells[k][0] for k in g), sum(xs)/len(xs), sum(zs)/len(zs), sum(lane)/len(lane)))
rows.sort(key=lambda r:-r[0])
c=collections.Counter((r[0],r[1]) for r in rows); print(c.most_common(12))
for r in rows[:15]: print(r)
pickle.dump(rows,open('junc_clusters.pkl','wb'))
# a few asphalt (lane>90) small clusters
print('asphalt 4-way-ish:', [r for r in rows if r[4]>90 and r[1]==4][:8])
print('asphalt T:', [r for r in rows if r[4]>90 and r[1]==3 and r[0]<=2][:8])
print('dirt:', [r for r in rows if r[4]<40][:8])
