r"""patch_trail.py (2026-11-20): racemod `linger` part 3, engine smoke joins into a trail at speed + the player's darkness
(0.30 at 60 %, 0.35 at 100 % engine damage). ATOMIC edit of racemod.py (temp file, py_compile, os.replace)."""
import os
import py_compile
import shutil
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
HERE = os.path.dirname(os.path.abspath(__file__))
s = open(PATH, encoding="utf-8").read()
if "ES3_EVERY" in s:
    sys.exit("already patched")


def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a[:100])
    s = s.replace(a, b)


rep('''ES_K_HALF, ES_K_FULL = 1.186, 0.5
ES_KB = (ES_K_HALF - ES_K_FULL) / 0.5            # 1.372
ES_KA = ES_K_HALF + 0.5 * ES_KB                  # 1.872
ES_EVERY = HL_VA + 0x1DF20                       # .. +0x1DF40
''', '''ES_K_HALF, ES_K_FULL = 1.186, 0.5                # 11-13; ES_K_HALF still caps the darkness factor (below ~42 % damage)
# 2026-11-20 (player: "a bit sparse now ... I hate when I see a black blob separated when the damaged car is in fast
# pace"; modal (investigations\\2026-11-20-smoke\\trail_options_100.png) C "joined trail, each puff as dark as now", with
# "darkness 0.30 at 60 percent damage, and 0.35 at 100 percent" - same at every speed, parked too). The darkness line
# now goes through those two points; the game's own alpha is (d - 0.25) x 4/3 x 0.65 (0x005697f0, 0x005697ec).
ES_DARK = ((0.6, 0.30), (1.0, 0.35))
_ES_K = [a / ((d - 0.25) * (4.0 / 3.0) * 0.65) for d, a in ES_DARK]
ES_KB = (_ES_K[0] - _ES_K[1]) / (ES_DARK[1][0] - ES_DARK[0][0])     # 1.126 (11-13: 1.372)
ES_KA = _ES_K[0] + ES_DARK[0][0] * ES_KB                           # 1.665 (11-13: 1.872)
# The TRAIL at speed: two puffs in a row land 0.5 x v x interval apart (a puff keeps half the car's velocity and has no
# drag: 0x00434a8f, 0x0041cc17; car+0xc20 = the body's linear velocity, copied at 0x004536bf), so the timer alone strewed
# 6 m blobs at 100 km/h. Now:
#   0x00434a31 -> ES3_EVERY: interval = max(min(the 11-13 timer, 2 ES_SPACE_M / |v xz|), 1 / ES_RATE_MAX); a parked
#     car (v = 0) keeps the timer exactly; xmm1 / xmm3 come out as the game has them
#   0x00434b0e -> ES3_SIZE: a puff is born max(0.5 d, ES_TOUCH x gap) wide, gap = 0.5 |v xz| x the time since the last
#     puff ([car+0x1eac]), at most ES_BORN_MAX (that timer also runs while the engine is healthy: the FIRST puff after
#     the damage would be huge)
ES_SPACE_M, ES_RATE_MAX, ES_TOUCH, ES_BORN_MAX = 1.0, 20.0, 0.8, 1.5
ES3_EVERY = HL_VA + 0x1D700                      # .. +0x1D760 (free: after plantseed's cave, before HK_CAVE)
ES3_SIZE = HL_VA + 0x1D760                       # .. +0x1D7A0
ES3_DATA = HL_VA + 0x1D7A0                       # 2 x spacing, shortest interval, v^2 floor, touch / 2, widest (.. +0x1D7B4)
ES3_2S, ES3_TMIN, ES3_V2MIN, ES3_TOUCH, ES3_BORNMAX = (ES3_DATA + 4 * i for i in range(5))
ES_EVERY = HL_VA + 0x1DF20                       # .. +0x1DF40 (11-13's interval cave; unused since 11-20: ES3_EVERY)
''')

rep('''    every = _s2asm(f"""
        mulss xmm1, xmm2
        movss xmm2, dword ptr [0x0056854c]
        subss xmm2, xmm1
        mulss xmm2, dword ptr [{ES2_EVX:#x}]
        jmp 0x00434a41
    """, ES_EVERY, ES_GROWC)
''', '''    every = _s2asm(f"""
        mulss xmm1, xmm2
        movss xmm2, dword ptr [0x0056854c]
        subss xmm2, xmm1
        mulss xmm2, dword ptr [{ES2_EVX:#x}]
        sub esp, 0x20
        movups xmmword ptr [esp], xmm1
        movups xmmword ptr [esp+0x10], xmm3
        movss xmm1, dword ptr [esi+0xc20]
        mulss xmm1, xmm1
        movss xmm3, dword ptr [esi+0xc28]
        mulss xmm3, xmm3
        addss xmm1, xmm3
        maxss xmm1, dword ptr [{ES3_V2MIN:#x}]
        sqrtss xmm1, xmm1
        movss xmm3, dword ptr [{ES3_2S:#x}]
        divss xmm3, xmm1
        minss xmm2, xmm3
        maxss xmm2, dword ptr [{ES3_TMIN:#x}]
        movups xmm1, xmmword ptr [esp]
        movups xmm3, xmmword ptr [esp+0x10]
        add esp, 0x20
        jmp 0x00434a41
    """, ES3_EVERY, ES3_SIZE)
    size = _s2asm(f"""
        mulss xmm1, xmm3
        movss xmm4, dword ptr [esi+0xc20]
        mulss xmm4, xmm4
        movss xmm5, dword ptr [esi+0xc28]
        mulss xmm5, xmm5
        addss xmm4, xmm5
        sqrtss xmm4, xmm4
        mulss xmm4, dword ptr [esi+0x1eac]
        mulss xmm4, dword ptr [{ES3_TOUCH:#x}]
        minss xmm4, dword ptr [{ES3_BORNMAX:#x}]
        maxss xmm1, xmm4
        movss dword ptr [esp], xmm1
        jmp 0x00434b17
    """, ES3_SIZE, ES3_DATA)
    data3 = struct.pack("<5f", 2.0 * ES_SPACE_M, 1.0 / ES_RATE_MAX, 1e-4, 0.5 * ES_TOUCH, ES_BORN_MAX)
''')

rep('''        (0x00434A31, bytes.fromhex("f30f59caf30f10154c855600f30f5cd1"), _s2jmp(0x00434A31, ES_EVERY, 16),
         f"engine smoke: a puff {ES_EVERY_X:g} x less often"),
''', '''        (0x00434A31, bytes.fromhex("f30f59caf30f10154c855600f30f5cd1"), _s2jmp(0x00434A31, ES3_EVERY, 16),
         f"engine smoke: a puff {ES_EVERY_X:g} x less often - or every {ES_SPACE_M:g} m driven (at most "
         f"{ES_RATE_MAX:g} a second)"),
        (0x00434B0E, bytes.fromhex("f30f59cbf30f110c24"), _s2jmp(0x00434B0E, ES3_SIZE, 9),
         f"engine smoke: at speed a puff is born wide enough to touch the last one (at most {ES_BORN_MAX:g} m)"),
''')

rep('''        (ES_EVERY, bytes(len(every)), every, "engine smoke: the interval cave"),
''', '''        (ES3_EVERY, bytes(len(every)), every, "engine smoke: the interval cave (the timer, or the distance)"),
        (ES3_SIZE, bytes(len(size)), size, "engine smoke: the birth-width cave"),
        (ES3_DATA, bytes(len(data3)), data3, "engine smoke: 2 x spacing, shortest interval, v^2 floor, touch / 2, widest"),
''')

rep('''f"engine smoke: darkness x min({ES_K_HALF:g}, {ES_KA:.3f} - {ES_KB:.3f} d) - as dark as stock at 50 % damage"''',
    '''f"engine smoke: darkness x min({ES_K_HALF:g}, {ES_KA:.3f} - {ES_KB:.3f} d) - 0.30 at 60 %, 0.35 at 100 % damage"''')

rep('''assert NO_CAVE + 0x40 <= PS_CAVE and PS_CAVE + 0x80 <= HL_VA + 0x1D800   # HK_CAVE (defined further down)''',
    '''assert NO_CAVE + 0x40 <= PS_CAVE and PS_CAVE + 0x80 <= ES3_EVERY and ES3_DATA + 0x20 <= HL_VA + 0x1D800   # HK_CAVE''')

shutil.copy2(PATH, os.path.join(HERE, "racemod.py.before-trail"))
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, PATH)
print("racemod.py patched")
