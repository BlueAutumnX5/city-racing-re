"""divsites.py - every idiv/div in game.exe whose divisor was loaded from a byte at +0x20 a few bytes before (read-only)."""
import re, struct
EXE = r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
b = open(EXE, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]; nsec = struct.unpack_from("<H", b, pe+6)[0]; opt = struct.unpack_from("<H", b, pe+20)[0]
secs = []
for i in range(nsec):
    o = pe+24+opt+i*40; name = b[o:o+8].rstrip(b"\0"); vs, va, rs, ra = struct.unpack_from("<4I", b, o+8); secs.append((name, va, ra, rs))
def va(off):
    for n, v, r, s in secs:
        if r <= off < r+s: return 0x400000 + v + off - r
# movzx r32, byte [base+0x20]  = 0F B6 /r with mod=01 disp8 0x20  (or with SIB)
for m in re.finditer(rb"\x0f\xb6[\x40-\x7f]\x20|\x0f\xb6[\x44\x4c\x54\x5c\x64\x6c\x74\x7c].\x20", b):
    s = m.start(); win = b[s:s+16]
    for j in range(len(m.group()), 14):
        if win[j] == 0xF7 and (win[j+1] & 0xF8) in (0xF8, 0xF0):
            print(hex(va(s)), win[:j+2].hex(" "))
            break
