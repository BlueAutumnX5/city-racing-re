import sys, struct, capstone, re
EXE=r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
b=open(EXE,'rb').read()
pe=struct.unpack_from('<I',b,0x3c)[0]; ns=struct.unpack_from('<H',b,pe+6)[0]; oh=struct.unpack_from('<H',b,pe+20)[0]
ib=struct.unpack_from('<I',b,pe+52)[0]
secs=[]
for i in range(ns):
    o=pe+24+oh+i*40
    name=b[o:o+8].rstrip(b'\0').decode(); vs,va,rs,ra=struct.unpack_from('<IIII',b,o+8)
    secs.append((name,va,vs,ra,rs))
print(secs)
name,va,vs,ra,rs=secs[0]
md=capstone.Cs(capstone.CS_ARCH_X86,capstone.CS_MODE_32); md.skipdata=True
code=b[ra:ra+rs]
pats=[re.compile(p) for p in sys.argv[1:]]
for ins in md.disasm(code, ib+va):
    s=f"{ins.mnemonic} {ins.op_str}"
    if any(p.search(s) for p in pats): print(hex(ins.address), s)
