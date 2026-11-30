"""Car limit, build step 3 (2026-11-13): racemod `carlimit` (+ the internal `clpolice`) from the reviewed site table
(sites_table.txt), the glow batch A raise and the Traffic cars slider range. See AUDIT.txt."""
import ast
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
T = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-13-carlimit\sites_table.txt"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")
src = open(T, encoding="utf-8").read()
table = ast.literal_eval(src[src.index("["):src.index("]\n#") + 1])


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:90], s.count(old))
    s = s.replace(old, new)


# glow A: 20000 -> 60000 vertices (each car's glow sets ~80; 16-bit indices stay < 65536)
rep("GLOW_A = 20000                                  # vertices (stock 5000)\n",
    "GLOW_A = 60000                                  # vertices (stock 5000; 20000 until 2026-11-13 carlimit: ~80 a car)\n")
rep("TRAFFIC_CARS_RANGE = (10, 60)\n",
    "TRAFFIC_CARS_RANGE = (10, 252)                   # above 60 needs `carlimit` (the 64-slot list refuses the rest)\n")

rows = ",\n".join(f"    ({a:#010x}, \"{o}\", {e:#010x}, {l!r})" for a, o, e, l in table)
block = '''

# ---- carlimit: more than 64 cars (player 2026-11-13: "Anywhere 60-280 m, even + raise the 60-car limit"; "go, slowly
# and surely"). Audit: investigations\\2026-11-13-carlimit\\AUDIT.txt. The traffic manager 0x02649368 (one static object,
# every caller proven) keeps every car (slot 0 = yours, traffic, police, racers) in 64 pointers at +0x28; the count
# +0x128 and target +0x12c stay where they are. The list moves to CL_LIST (.crhl zero tail, CL_N pointers):
#  - 35 list instructions in 22 manager functions: each site (+ the instructions after it, to 5 bytes) -> a cave with
#    the same instructions, the list operand [this + 0x28 / 0x2c (+ i*4)] -> [this + CL_LIST - manager (+4)]; generated
#    once from the stock exe by gen_sites.py (refuses a branch / jump-table target inside the moved bytes: none)
#  - the cap 0x004400f4 `cmp [esi+0x128], 0x40; jb` -> CL_N; the constructor's memset 0x0043ff39 -> CL_N x 4
#  - absolute: 0x004671cc (after a load: list[0] = your car), 0x00469750 / 0x00469798 (the minimap's car icons)
#  - racerfree's jump 0x00442de2 is re-aimed (same 12 bytes, applied after racerfree: ORDER_LAST) at CL_RF = its
#    count + clamp on the new list / CL_N; with morepolice, `clpolice` does the same for 0x00442e3c
CL_SITES = [
''' + rows + '''
]
CL_N_RANGE, CL_N_DEFAULT = (64, 256), 128
CL_N = CL_N_DEFAULT
CL_LIST = HL_VA + 0x153000                       # CL_N pointers in .crhl's zero tail (linger's pool ends +0x153000)
CL_CAVES = HL_VA + 0x1F200                       # .. +0x1FE00 the caves (free up to the cookie at +0x20000)
CL_CAVES_END = HL_VA + 0x1FE00
CL_PCAVE = HL_VA + 0x1FE00                       # .. +0x1FF00 clpolice's cave
assert CL_LIST + 4 * CL_N_RANGE[1] <= HL_VA + HL_VSIZE


def _carlimit():
    d = CL_LIST - TRAFFIC_MGR
    p, at = [], CL_CAVES
    for site, orig, end, lines in CL_SITES:
        orig = bytes.fromhex(orig)
        asm_ = "\\n".join(l.format(D=f"{d:#x}", D4=f"{d + 4:#x}") for l in lines) + f"\\njmp {end:#x}"
        code = _s2asm(asm_, at, CL_CAVES_END)
        p.append((site, orig, _s2jmp(site, at, len(orig)), f"car list: {lines[0].split(',')[0]} -> the {CL_N}-car list"))
        p.append((at, bytes(len(code)), code, f"car list cave for {site:#x}"))
        at += (len(code) + 3) & ~3
    cap = _s2asm(f"""
        cmp dword ptr [esi+0x128], {CL_N:#x}
        jb 0x00440112
        jmp 0x004400fd
    """, at, CL_CAVES_END)
    p.append((0x004400F4, bytes.fromhex("83be28010000407215"), _s2jmp(0x004400F4, at, 9),
              f"create car: the list holds {CL_N} (was 64)"))
    p.append((at, bytes(len(cap)), cap, "car cap cave"))
    at += (len(cap) + 3) & ~3
    rf = _s2asm(f"""
        push eax
        push ecx
        push edx
        mov ecx, dword ptr [edi+0x128]
        xor edx, edx
    count:
        dec ecx
        js counted
        mov eax, dword ptr [ecx*4+{CL_LIST:#x}]
        test eax, eax
        je count
        cmp dword ptr [eax+0xc8c], 1
        jne count
        inc edx
        jmp count
    counted:
        mov eax, dword ptr [esp+8]
        add eax, edx
        cmp eax, {CL_N}
        jbe clamped
        mov eax, {CL_N}
    clamped:
        mov dword ptr [edi+0x12c], eax
        pop edx
        pop ecx
        add esp, 4
        cmp eax, dword ptr [edi+0x128]
        jbe 0x004431b3
        jmp 0x00442dee
    """, at, CL_CAVES_END)
    p.append((0x00442DE2, b"\\xe9" + struct.pack("<i", RACERFREE_CAVE - (0x00442DE2 + 5)) + b"\\x90" * 7,
              _s2jmp(0x00442DE2, at, 12), f"traffic target + race opponents, clamped to {CL_N} (racerfree on the new list)"))
    p.append((at, bytes(len(rf)), rf, "racerfree on the new list"))
    at += len(rf)
    p += [
        (0x0043FF39, bytes.fromhex("6800010000"), b"\\x68" + struct.pack("<I", 4 * CL_N),
         f"car manager constructor: clear {CL_N} slots"),
        (0x004671CD, struct.pack("<I", TRAFFIC_MGR + 0x28), struct.pack("<I", CL_LIST), "after a load: your car = new list[0]"),
        (0x00469753, struct.pack("<I", TRAFFIC_MGR + 0x28), struct.pack("<I", CL_LIST), "minimap car icons: the new list"),
        (0x0046979B, struct.pack("<I", TRAFFIC_MGR + 0x28), struct.pack("<I", CL_LIST), "minimap car icons: the new list"),
    ]
    assert at <= CL_CAVES_END, f"carlimit caves end at {at:#x}"
    return p


def _clpolice():
    code = _s2asm(f"""
        push ebp
        xor ebp, ebp
        xor eax, eax
        xor ecx, ecx
    count:
        cmp ecx, dword ptr [edi+0x128]
        jae counted
        mov edx, dword ptr [ecx*4+{CL_LIST:#x}]
        inc ecx
        test edx, edx
        je count
        cmp dword ptr [edx+0xc8c], 2
        jne count
        inc eax
        jmp count
    counted:
        cmp eax, {POLICE_MAX}
        jae full
        jmp 0x00442e47
    full:
        jmp 0x00442e7c
    """, CL_PCAVE, CL_PCAVE + 0x100)
    return [
        (0x00442E3C, _s2jmp(0x00442E3C, POLICE_CAVE, 11), _s2jmp(0x00442E3C, CL_PCAVE, 11),
         f"police cap (morepolice, max {POLICE_MAX}) counted on the new car list"),
        (CL_PCAVE, bytes(len(code)), code, "morepolice on the new list"),
    ]


def set_carlimit(n):
    global CL_N
    lo, hi = CL_N_RANGE
    if float(n) != int(float(n)) or not lo <= int(float(n)) <= hi:
        raise ValueError(f"car limit {n} is not a whole number in {lo}..{hi}")
    CL_N = int(float(n))
    PATCHES["carlimit"] = _carlimit()


set_carlimit(_saved("car_limit", CL_N_DEFAULT))
PATCHES["clpolice"] = _clpolice()
'''
anchor = "\n\nset_birdcam(_saved(\"bird_height_m\", BIRD_H_DEFAULT), _saved(\"bird_tilt_deg\", BIRD_TILT_DEFAULT))\n"
rep(anchor, block + anchor)

# morepolice's slider rebuilds clpolice too
rep('''    PATCHES["morepolice"] = [''', '''    if "clpolice" in PATCHES:
        PATCHES["clpolice"] = _clpolice()
    PATCHES["morepolice"] = [''')

rep('"birdcam", "mapicons", "hudkey", "linger", "trafspread", "waterlevel",',
    '"birdcam", "mapicons", "hudkey", "linger", "trafspread", "carlimit", "waterlevel",')
rep('"trafspread": ["hlsect", "view"],', '"trafspread": ["hlsect", "view"], "carlimit": ["hlsect", "racerfree"],')
rep('ORDER_FIRST = ("modsect", "hlsect", "tmsect", "headlights", "manual", "drivetrain", "crashhook")\n',
    'ORDER_FIRST = ("modsect", "hlsect", "tmsect", "headlights", "manual", "drivetrain", "crashhook")\n'
    '# stacked ON TOP of racerfree / morepolice (same-length jumps re-aimed), so after everything else\n'
    'ORDER_LAST = ("carlimit", "clpolice")\n')
rep('''    names = [n for n in ORDER_FIRST if n in names] + [n for n in names if n not in ORDER_FIRST]
    ensure_backup()''', '''    if "carlimit" in names and "morepolice" in names and "clpolice" not in names:
        names.append("clpolice")                 # morepolice's police count on carlimit's list
    names = ([n for n in ORDER_FIRST if n in names] + [n for n in names if n not in ORDER_FIRST + ORDER_LAST]
             + [n for n in ORDER_LAST if n in names])
    ensure_backup()''')
rep('''    "trafcars": ("traffic_cars", lambda v: set_traffic(cars=v), lambda: TRAFFIC_CARS, "cars", TRAFFIC_CARS_RANGE, 60),
''', '''    "trafcars": ("traffic_cars", lambda v: set_traffic(cars=v), lambda: TRAFFIC_CARS, "cars", TRAFFIC_CARS_RANGE, 60),
    "carlimit": ("car_limit", lambda v: set_carlimit(v), lambda: CL_N, "cars", CL_N_RANGE, CL_N_DEFAULT),
''')
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))
print("carlimit written:", len(table), "site caves")
