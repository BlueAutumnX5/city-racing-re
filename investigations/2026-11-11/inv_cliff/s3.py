import pickle, re, sys
lines = pickle.load(open('dis.pkl','rb'))
pat = re.compile(sys.argv[1])
for a,m,o in lines:
    s = f"{m} {o}"
    if pat.search(s): print(f"{a:08x} {s}")
