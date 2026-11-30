import x, re, struct, pickle
x.md.skipdata = True
b, d = x.text()
lines = []
for ins in x.md.disasm(d, b):
    lines.append((ins.address, ins.mnemonic, ins.op_str))
pickle.dump(lines, open('dis.pkl','wb'))
print(len(lines))
print(x.rd(0x569600, 0x40))
