import sys, struct
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
for tag,data in (('factory',common.ST),('editor',common.ED)):
    G = common.pmap(data, "World")['Data/Landscape/GlobalRoute.dat']
    N=600
    ys={}
    for i in range(N*N):
        if G[i*48]==3: ys[i]=struct.unpack_from('<f',G,i*48+8)[0]
    pairs=[]
    for i,y in ys.items():
        c,r=i%N,i//N
        for dc,dr in ((1,0),(0,1),(1,1),(1,-1)):
            j=(r+dr)*N+c+dc
            if j in ys: pairs.append((abs(ys[j]-y),(c,r),(c+dc,r+dr),round(y,2),round(ys[j],2)))
    pairs.sort(reverse=True)
    print(tag,'touching kind-3 pairs',len(pairs))
    for p in pairs[:12]: print('  dy %.2f'%p[0],p[1:])
    for t in (4,6,8,10,12):
        print('  pairs with dy >',t,':',sum(1 for p in pairs if p[0]>t))
