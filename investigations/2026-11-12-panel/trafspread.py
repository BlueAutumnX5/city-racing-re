"""Player 2026-11-13 (modal): traffic despawn / render 300 kept (the racers' mess stays for the next lap) - new cars
"Anywhere 60-280 m, even" (+ raise the 60-car limit: a separate job) - "make the sliders for traffic amounts too" -
"move See Further to AI Behavior". New extra `trafspread`; `view` gets a Traffic cars slider (10..60 for now)."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:90], s.count(old))
    s = s.replace(old, new)


rep("TRAFFIC_RENDER = 150.0\n", """TRAFFIC_RENDER = 150.0
# Traffic cars (player 2026-11-13: "make the sliders for traffic amounts too"): the spawner's target is
# density x (Traffic x 4 + K) + 4 (0x00442da2; Game.ini Traffic=2 -> x 8); `view` sets K = TRAFFIC_CARS - 12, so a
# fully dense place asks for TRAFFIC_CARS (your car included; race opponents come on top, racerfree). The 64-slot car
# list caps it at 60 until that limit is raised.
TRAFFIC_CARS = 60
TRAFFIC_CARS_RANGE = (10, 60)
""")
rep("""        (0x00442dab, struct.pack("<I", 3), struct.pack("<I", 48),
         "traffic target: density*(Traffic*4+48)+4 -> max 60 (incl. your car)"),""",
    """        (0x00442dab, struct.pack("<I", 3), struct.pack("<I", TRAFFIC_CARS - 12),
         f"traffic target: density*(Traffic*4+{TRAFFIC_CARS - 12})+4 -> max {TRAFFIC_CARS} (incl. your car)"),""")
rep('''def set_traffic(spawn=None, despawn=None, render=None):
    """(Re)build `view` and `spawnreach` for the three traffic distances, in metres."""
    global TRAFFIC_SPAWN, TRAFFIC_DESPAWN, TRAFFIC_RENDER, SPAWN_REACH
''', '''def set_traffic(spawn=None, despawn=None, render=None, cars=None):
    """(Re)build `view`, `spawnreach` and `trafspread` for the three traffic distances (metres) and the car count."""
    global TRAFFIC_SPAWN, TRAFFIC_DESPAWN, TRAFFIC_RENDER, SPAWN_REACH, TRAFFIC_CARS
    if cars is not None:
        lo, hi = TRAFFIC_CARS_RANGE
        if float(cars) != int(float(cars)) or not lo <= int(float(cars)) <= hi:
            raise ValueError(f"traffic cars {cars} is not a whole number in {lo}..{hi}")
        TRAFFIC_CARS = int(float(cars))
''')
rep('''    if "spawnreach" in PATCHES:
        PATCHES["spawnreach"] = _spawnreach()
''', '''    if "spawnreach" in PATCHES:
        PATCHES["spawnreach"] = _spawnreach()
    if "trafspread" in PATCHES:
        PATCHES["trafspread"] = _trafspread()
''')

anchor = "\n\nset_birdcam(_saved(\"bird_height_m\", BIRD_H_DEFAULT), _saved(\"bird_tilt_deg\", BIRD_TILT_DEFAULT))\n"
rep(anchor, '''

# ---- trafspread: new traffic anywhere from SP_MIN to the spawn distance, spread evenly (player 2026-11-13 modal:
# "Anywhere 60-280 m, even"; despawn / render 300 kept so the racers' mess stays for the next lap). The spawner
# 0x00442c90 reads the ring distance once per attempt (0x00442e84 `movss xmm1,[0x569a58]`, then [esp+0xc] -> the
# route builder: the car lands ~that far from the camera's road cell). Instead each attempt draws its own distance
# D = sqrt(SP_MIN^2 + u (S^2 - SP_MIN^2)), u uniform in [0, 1) from a private xorshift32 (the game's rand() stream -
# race generation - is untouched): as many cars per square metre near you as far out. eax / ecx / edx (the anchor,
# stored at 0x00442ebe..) and xmm0 (0, stored at 0x00442e8c..) are kept; police keep their own ring (0x00569a54).
SP_MIN = 60.0
SP_CAVE = HL_VA + 0x1DB00                        # .. +0x1DB60
SP_DATA = HL_VA + 0x1DB60                        # rng state, SP_MIN^2, S^2 - SP_MIN^2, 2^-24


def _trafspread():
    lo = min(SP_MIN, TRAFFIC_SPAWN)
    cave = _s2asm(f"""
        push eax
        push edx
        mov eax, dword ptr [{SP_DATA:#x}]
        mov edx, eax
        shl edx, 13
        xor eax, edx
        mov edx, eax
        shr edx, 17
        xor eax, edx
        mov edx, eax
        shl edx, 5
        xor eax, edx
        mov dword ptr [{SP_DATA:#x}], eax
        shr eax, 8
        cvtsi2ss xmm1, eax
        mulss xmm1, dword ptr [{SP_DATA + 12:#x}]
        mulss xmm1, dword ptr [{SP_DATA + 8:#x}]
        addss xmm1, dword ptr [{SP_DATA + 4:#x}]
        sqrtss xmm1, xmm1
        pop edx
        pop eax
        jmp 0x00442e8c
    """, SP_CAVE, SP_DATA)
    data = struct.pack("<Ifff", 0x2545F491, lo * lo, TRAFFIC_SPAWN ** 2 - lo * lo, 2.0 ** -24)
    return [
        (0x00442E84, bytes.fromhex("f30f100d589a5600"), _s2jmp(0x00442E84, SP_CAVE, 8),
         f"traffic spawn: anywhere {lo:g}..{TRAFFIC_SPAWN:g} m, as many per square metre near as far"),
        (SP_CAVE, bytes(len(cave)), cave, f"traffic spread cave ({len(cave)} bytes)"),
        (SP_DATA, bytes(len(data)), data, "traffic spread: rng, min^2, range^2, 2^-24"),
    ]


PATCHES["trafspread"] = _trafspread()
''' + anchor)

rep('"birdcam", "mapicons", "hudkey", "linger", "waterlevel",', '"birdcam", "mapicons", "hudkey", "linger", "trafspread", "waterlevel",')
rep('"linger": ["hlsect"],', '"linger": ["hlsect"], "trafspread": ["hlsect", "view"],')
rep('''    "trafrender": ("traffic_render_m", lambda v: set_traffic(render=v), lambda: TRAFFIC_RENDER, "m", RENDER_RANGE, 150.0),
''', '''    "trafrender": ("traffic_render_m", lambda v: set_traffic(render=v), lambda: TRAFFIC_RENDER, "m", RENDER_RANGE, 150.0),
    "trafcars": ("traffic_cars", lambda v: set_traffic(cars=v), lambda: TRAFFIC_CARS, "cars", TRAFFIC_CARS_RANGE, 60),
''')
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))

q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
qn = "\r\n" if "\r\n" in t else "\n"
t = t.replace("\r\n", "\n")


def rq(old, new):
    global t
    assert t.count(old) == 1, (old[:90], t.count(old))
    t = t.replace(old, new)


rq('SUB_ROWS = {"view": ("trafspawn", "trafdespawn", "trafrender"),',
   'SUB_ROWS = {"view": ("trafcars", "trafspawn", "trafdespawn", "trafrender"),')
rq('    "trafspawn": ("Traffic spawn distance", 20, "%.0f"),\n',
   '    "trafcars": ("Traffic cars", 1, "%.0f"),\n    "trafspawn": ("Traffic spawn distance", 20, "%.0f"),\n')
rq('    "trafspawn": "How far from the camera new traffic cars start',
   '    "trafcars": "How many traffic cars the game keeps around you in a busy place, your own car included (10..60, '
   'normal 60). Quiet places (forest, countryside) get fewer, as the map says. Race opponents come on top.\\n\\n'
   'The game cannot hold more than 60 for now.",\n'
   '    "trafspawn": "How far from the camera new traffic cars start')
a = t.index('    "view": ("See further",')
rq_new = r'''    "trafspread": ("Traffic everywhere", "New traffic appears anywhere from 60 m out to the spawn distance, evenly.",
                   "Normally every new traffic car appears on a ring exactly at the spawn distance, so with a long spawn "
                   "distance the cars crowd far away and your own streets are empty.\n\nWith this, each new car picks "
                   "a random spot from 60 m out to the spawn distance, with the same number of cars per street near "
                   "you as far away. Cars that appear in view fade in over a second. Needs See further."),
'''
t = t[:a] + rq_new + t[a:]
rq('''        ("Camera and screen", ("birdcam", "camfix", "overlay", "hudkey", "mapicons", "panini", "rpmdial", "view", "shiftbar", "hudfix",''',
   '''        ("Camera and screen", ("birdcam", "camfix", "overlay", "hudkey", "mapicons", "panini", "rpmdial", "shiftbar", "hudfix",''')
rq('''        ("Racers, traffic and police", ("aigears", "evade", "racergod", "wantedhits", "morepolice", "racers", "policefix",''',
   '''        ("Racers, traffic and police", ("aigears", "evade", "racergod", "wantedhits", "morepolice", "racers", "policefix",
                                        "view", "trafspread",''')
open(q, "wb").write(t.replace("\n", qn).encode("utf-8"))
print("trafspread + traffic cars + See further moved")
