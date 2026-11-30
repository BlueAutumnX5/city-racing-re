r"""patch_plantseed.py (2026-11-20): racemod extra `plantseed` (generated rocks + trees keep their look). ATOMIC edit of racemod.py."""
import os
import py_compile
import sys

PATH = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(PATH, encoding="utf-8").read()
if 'PATCHES["plantseed"]' in s:
    sys.exit("already patched")


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (s.count(a), a[:90])
    s = s.replace(a, b)


rep('''PATCHES["natureobj"] = natureobj_patches(NO_CAVE)
''', '''PATCHES["natureobj"] = natureobj_patches(NO_CAVE)

# ---- plantseed: generated rocks and trees keep their look (player 2026-11-20, modal "Rocks and trees"; their report: "rocks
# is normal, but changing colors" when the World Editor takes a rock). The planting 0x0042e930(kind) seeds rand once per part
# (srand(part * 123) at 0x0042e99e) and walks the part's 30 x 30 place-map cells; every tree (kind 1) and rock (kind 2) is
# made by one call, CreateFieldObject 0x00450880 at 0x0042ed4c, whose model pick (the model is the texture: the colour) and
# tilt draw rand(). So one rock or tree taken away or added gives every LATER one of that part other numbers: other models,
# colours, tilts - live in the editor (the part replants) and again at every load. Here that call first seeds rand from the
# cell's own place-map index (the very number the loop just read: ((zz * 600 + xx) * 30 + row * 600 + column), mixed so
# neighbouring cells do not start alike: the C runtime's LCG gives near-equal first numbers for seeds 1, 2, 3): a tree's or
# rock's look depends on its own cell only. Grass (kind 0: its own call, own srand, own CreateFieldObject site 0x0042ecf2) is
# not touched. One time: every generated rock and tree gets a new random look (same places). Tree crowns still shuffle
# (0x0044da20 shuffles a leaf list shared by every tree of a model).
PS_CAVE = HL_VA + 0x1D680                        # .. +0x1D700 (free gap after natureobj's cave, before HK_CAVE)
PS_SITE = 0x0042ED4C                             # mov ecx, 0x0263f328; call 0x00450880 (10 bytes, both kinds)
PS_MIX = (0x9E3779B1, 0x85EBCA6B)


def plantseed_seed(cell):
    """the seed the cave gives a cell (plantseedcheck.py checks the cave against this)"""
    x = (cell * PS_MIX[0]) & 0xFFFFFFFF
    x ^= x >> 15
    x = (x * PS_MIX[1]) & 0xFFFFFFFF
    x ^= x >> 13
    return x


def plantseed_patches(base):
    m0 = PS_MIX[0] - (1 << 32) if PS_MIX[0] >= 1 << 31 else PS_MIX[0]
    m1 = PS_MIX[1] - (1 << 32) if PS_MIX[1] >= 1 << 31 else PS_MIX[1]
    cave = _s2asm(f"""
        pushad
        mov eax, dword ptr [edi+4]
        imul eax, eax, 600
        add eax, dword ptr [edi]
        imul eax, esi
        add eax, dword ptr [esp+0x44]
        add eax, ebp
        imul eax, eax, {m0}
        mov ecx, eax
        shr ecx, 15
        xor eax, ecx
        imul eax, eax, {m1}
        mov ecx, eax
        shr ecx, 13
        xor eax, ecx
        push eax
        call 0x0054ab91
        add esp, 4
        popad
        mov ecx, 0x0263f328
        call 0x00450880
        jmp 0x0042ed56
    """, base, base + 0x80)
    return [
        (PS_SITE, bytes.fromhex("b928f36302e82a1b0200"), _s2jmp(PS_SITE, base, 10),
         "plantseed: a generated tree / rock seeds rand from its own cell before it is made"),
        (base, bytes(len(cave)), cave, f"plantseed cave ({len(cave)} bytes)"),
    ]


PATCHES["plantseed"] = plantseed_patches(PS_CAVE)
assert NO_CAVE + 0x40 <= PS_CAVE and PS_CAVE + 0x80 <= HL_VA + 0x1D800   # HK_CAVE (defined further down)
''')
rep('''"natureobj": ["hlsect"], ''', '''"natureobj": ["hlsect"], "plantseed": ["hlsect"], ''')
rep('''RELOCATABLE = {"tallland": tallland_patches, "linkpath": linkpath_patches, "objup": objup_patches,
               "natureobj": natureobj_patches}''', '''RELOCATABLE = {"tallland": tallland_patches, "linkpath": linkpath_patches, "objup": objup_patches,
               "natureobj": natureobj_patches, "plantseed": plantseed_patches}''')
rep('''"keeplinks", "tallland", "linkpath", "objup", "natureobj")''', '''"keeplinks", "tallland", "linkpath", "objup", "natureobj", "plantseed")''')
tmp = PATH + ".tmp"
open(tmp, "w", encoding="utf-8").write(s)
py_compile.compile(tmp, doraise=True)
os.replace(tmp, PATH)
print("racemod.py patched")
