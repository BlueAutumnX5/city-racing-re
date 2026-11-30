import x, struct, sys
def va_of(off):
    for b, v, r, rs in x.secs:
        if r <= off < r + rs: return b + off - r
def off_of(va):
    for b, v, r, rs in x.secs:
        if b <= va < b + rs: return r + va - b
def find_all(pat):
    out = []; i = x.exe.find(pat)
    while i >= 0: out.append(i); i = x.exe.find(pat, i + 1)
    return out
for name in sys.argv[1:]:
    i = x.exe.find(name.encode())
    td = va_of(i - 8)
    print(name, 'TD', hex(td))
    for c in find_all(struct.pack('<I', td)):
        col = va_of(c - 12)
        print(' COL?', hex(col), 'sig', struct.unpack('<I', x.exe[c-12:c-8])[0])
        for vr in find_all(struct.pack('<I', col)):
            vt = va_of(vr + 4)
            print('  vtable', hex(vt), [hex(struct.unpack('<I', x.exe[vr+4+4*k:vr+8+4*k])[0]) for k in range(16)])
            for a in x.imm_refs(vt): print('   vtable ref at', hex(a))
