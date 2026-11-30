"""Flood side project: copy the pristine game to its OWN folder and raise the sea.
Never touches the City Racing RE install.  Usage: floodpatch.py [metres above stock, default 5] [drag per second, default 0.4]

Every water use in game.exe is [0x12d0df4] (Max altitude, 80) x the float at 0x5682c8 (0.08) = 6.4 m:
surface, reflection, shoreline, car buoyancy, camera, trees. Only three other reads of that float
(pedestrian maths) have no altitude in them: they are repointed to a spare copy of 0.08."""
import os, re, shutil, struct, sys, hashlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pdis import SECS, data, text_insns, u32, rd

SRC = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native"
DST = r"D:\Projects Overflow\City Racing Flood"
K = 0x5682C8
MAX_ALT = 80.0
STOCK = 0.08
OTHERS = {0x445990: "f30f1025", 0x445F08: "f30f1025", 0x44840C: "f30f1005"}   # + the 4 address bytes
WATER_READS = 21                                                            # asserted, see below

rise = float(sys.argv[1]) if len(sys.argv) > 1 else 5.0
drag = float(sys.argv[2]) if len(sys.argv) > 2 else 0.4
level = MAX_ALT * STOCK + rise
factor = level / MAX_ALT

insns = list(text_insns())
reads = [i.address for i in insns if f"{K:#x}" in i.op_str]
assert all(a in reads for a in OTHERS), reads
waters = [a for a in reads if a not in OTHERS]
assert len(waters) == WATER_READS, len(waters)

# nothing may hold the constant's address as data
pack = struct.pack("<I", K)
for nm, va, sz, raw, rsz in SECS:
    if nm in (".rdata", ".data"):
        b = data[raw:raw + rsz]
        assert not [k for k in range(0, rsz - 3, 4) if b[k:k + 4] == pack], nm

# a spare dword: int3 padding after the `ret` at 0x42a671, which no code runs and nothing references
spare = 0x42A674
used = {int(m.group(0), 16) for i in insns for m in re.finditer(r"0x[0-9a-f]{6,8}", i.op_str)}
assert data[0:2] == b"MZ" and rd(0x42A671, 15) == bytes.fromhex("c3" + "cc" * 14)
assert not used & set(range(0x42A672, 0x42A680))
print(f"stock level {MAX_ALT * STOCK:.1f} m, new level {level:.1f} m, factor {factor:.4f}, spare dword {spare:#x}")

def off(v):
    for nm, va, sz, raw, rsz in SECS:
        if va <= v < va + rsz:
            return raw + v - va
    raise ValueError(hex(v))

exe = bytearray(data)
assert hashlib.sha256(exe).hexdigest()[:16].upper() == "8CEEB06A2C629D8E"   # clean exe minus the exit-URL byte
assert exe[off(K):off(K) + 4] == struct.pack("<f", STOCK)
exe[off(K):off(K) + 4] = struct.pack("<f", factor)
exe[off(spare):off(spare) + 4] = struct.pack("<f", STOCK)
for a, op in OTHERS.items():
    o = off(a)
    assert exe[o:o + 8] == bytes.fromhex(op) + pack, hex(a)
    exe[o + 4:o + 8] = struct.pack("<I", spare)

# circling camera: skip the takeover when the player's hull goes under (je -> jmp, same target)
CAM = 0x43995F
o = off(CAM)
assert exe[o:o + 2] == bytes.fromhex("0f84")
exe[o:o + 2] = bytes.fromhex("90e9")

# water drag: stock removes 10% of the velocity per FRAME. x/z become drag x dt (seconds, frame clock 0x12d04a8);
# y keeps the stock 0.1 so buoyancy stays as damped as before.
HOOK, BACK, DT, TENTH = 0x4397D4, 0x4397E4, 0x12D04A8, 0x568548
o = off(HOOK)
assert exe[o:o + 16] == bytes.fromhex("f30f1005") + struct.pack("<I", TENTH) + bytes.fromhex("f30f59d8f30f59e0"), hex(HOOK)
targets = {int(m.group(0), 16) for i in insns if i.mnemonic.startswith("j") or i.mnemonic == "call"
           for m in re.finditer(r"0x[0-9a-f]+", i.op_str)}
assert not targets & set(range(HOOK + 1, BACK))
# free space at the end of .text (racemod's astarfix stub used it in the RE build; this copy is separate)
cave = 0x567280
assert rd(cave, 48) == bytes(48)
assert not (used & set(range(cave, cave + 48))) and not (targets & set(range(cave, cave + 48)))
for nm, va, sz, raw, rsz in SECS:
    if nm == ".text":
        assert va <= cave and cave + 48 <= va + sz and cave + 48 <= va + rsz, (hex(va), hex(sz), hex(rsz))
KV = cave + 44
code = (bytes.fromhex("f30f1005") + struct.pack("<I", TENTH) + bytes.fromhex("f30f59e0")       # y: stock
        + bytes.fromhex("f30f1005") + struct.pack("<I", KV)
        + bytes.fromhex("f30f5905") + struct.pack("<I", DT)
        + bytes.fromhex("f30f59d8"))                                                          # x (xmm0 carries on to z)
code += bytes.fromhex("e9") + struct.pack("<i", BACK - (cave + len(code) + 5))
assert len(code) <= 44
exe[off(cave):off(cave) + len(code)] = code
exe[off(KV):off(KV) + 4] = struct.pack("<f", drag)
o = off(HOOK)
exe[o:o + 16] = bytes.fromhex("e9") + struct.pack("<i", cave - (HOOK + 5)) + bytes.fromhex("90") * 11
print(f"camera takeover off at {CAM:#x}; water drag {drag:g}/s in the cave at {cave:#x}")

if not os.path.isdir(DST):
    shutil.copytree(SRC, DST)
    print("copied the clean game to", DST)
with open(os.path.join(DST, "game.exe"), "wb") as f:
    f.write(exe)
back = open(os.path.join(DST, "game.exe"), "rb").read()
assert back == bytes(exe)
diff = [i for i in range(len(exe)) if exe[i] != data[i]]
print(f"{len(diff)} bytes differ from the clean exe, sha256 {hashlib.sha256(back).hexdigest()[:16].upper()}")
assert len(diff) <= 4 + 4 + 3 * 4 + 2 + 16 + 48
print(f"{len(waters)} water reads now see {level:.1f} m; {len(OTHERS)} pedestrian reads keep 0.08")
