import x, re, struct
print(hex(x.u32(0x5681d8)))
# imports: find name for IAT 0x5681d8
# find strings
for s in [b'AltitudeMap', b'GetExactAltitude', b'Landscape error']:
    i = x.exe.find(s)
    while i >= 0:
        # map raw to va
        for b,v,r,rs in x.secs:
            if r <= i < r+rs: va = b + i - r
        print(s, hex(va), [hex(a) for a in x.imm_refs(va)])
        i = x.exe.find(s, i+1)
# all instructions writing [reg+0x114]
b, d = x.text()
cnt=0
for ins in x.md.disasm(d, b):
    if ins.mnemonic in ('mov','movss','fstp') and re.match(r'(dword ptr )?\[e\w\w \+ 0x114\],', ins.op_str):
        print(hex(ins.address), ins.mnemonic, ins.op_str); cnt+=1
print(cnt)
