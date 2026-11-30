import pickle, sys
L = pickle.load(open(r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_cliff\dis.pkl", "rb"))
idx = {a: i for i, (a, m, o) in enumerate(L)}
before = int(sys.argv[2]) if len(sys.argv) > 2 else 8
after = int(sys.argv[3]) if len(sys.argv) > 3 else 12
for s in sys.argv[1].split(','):
    a = int(s, 16)
    i = idx[a]
    print('====', s)
    for a2, m, o in L[max(0, i - before):i + after]:
        print(f"{a2:08x} {m} {o}")
