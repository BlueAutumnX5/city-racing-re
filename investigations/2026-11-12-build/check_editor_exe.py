import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod

for label, path in [("Editor (installed)", r"D:\Projects Overflow\City Racing Editor\game.exe"),
                    ("RE game (installed)", r"C:\Program Files (x86)\GameTop.com\City Racing RE\game.exe")]:
    exe = open(path, "rb").read()
    secs = racemod.sections(exe)

    def rd(va, n):
        for b, v, r, rs in secs:
            if b <= va < b + v:
                return exe[r + va - b:r + va - b + n]

    objup = rd(0x004296E2, 1)[0] == 0xE9
    disp = struct.unpack("<I", rd(0x0043091E, 4))[0]
    k = struct.unpack("<f", rd(disp, 4))[0] if disp != 0x00568594 else 2.0
    keeplinks = rd(0x0042BE3F, 6) != bytes.fromhex("8d72ff8d4a01")
    print(f"{label}: objup {objup}, tallland K {k} (collision to {80 * k / 2 + 1:.0} m), keeplinks {keeplinks}")
