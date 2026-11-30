import sys, struct, capstone
EXE=r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
b=open(EXE,'rb').read()
IB=0x400000; TVA=0x1000; TRA=0x400
a=int(sys.argv[1],16); n=int(sys.argv[2],16)
md=capstone.Cs(capstone.CS_ARCH_X86,capstone.CS_MODE_32); md.skipdata=True
o=a-IB-TVA+TRA
for ins in md.disasm(b[o:o+n], a): print(hex(ins.address), ins.mnemonic, ins.op_str)
