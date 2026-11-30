"""voicescan.py - READ-ONLY: every CGameSound voice the CAudioManager (0x026b70b8) points at, found by scanning the
manager's first 0xC000 bytes for pointers whose target starts with "Data/Audio/". Prints offset in the manager, name,
type (+0x100: 2 = 3D), paused +0x108, base freq +0x114, min/max +0x11c/+0x120, and the 3D buffer +0x13c.
2026-11-22: where the police siren (Plc) voice lives while police chase the player."""
import os
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
from livewatch import Proc, find_pid  # noqa: E402

MGR = 0x026B70B8
p = Proc(find_pid())
raw = p.read(MGR, 0xC000)
seen = {}
for off in range(0, len(raw) - 4, 4):
    ptr = struct.unpack_from("<I", raw, off)[0]
    if ptr < 0x10000 or ptr in seen:
        continue
    try:
        head = p.read(ptr, 24)
    except OSError:
        continue
    if not head.startswith(b"Data/Audio/"):
        continue
    name = p.read(ptr, 64).split(b"\0")[0].decode("latin-1")
    typ, paused = struct.unpack("<I", p.read(ptr + 0x100, 4))[0], struct.unpack("<I", p.read(ptr + 0x108, 4))[0]
    freq = struct.unpack("<I", p.read(ptr + 0x114, 4))[0]
    mn, mx = struct.unpack("<2f", p.read(ptr + 0x11C, 8))
    b3 = struct.unpack("<I", p.read(ptr + 0x13C, 4))[0]
    seen[ptr] = (off, name, typ, paused, freq, mn, mx, b3)
fam = {}
for ptr, (off, name, typ, paused, freq, mn, mx, b3) in sorted(seen.items(), key=lambda kv: kv[1][0]):
    base = name.split("/")[-1].rstrip("0123456789.wav")
    if base.startswith(("Plc", "App", "Foo", "Ye")) or not fam.get(base):
        print(f"  mgr+{off:#06x} -> {ptr:#010x} {name:28s} type {typ} paused {paused} freq {freq} "
              f"min/max {mn:g}/{mx:g} 3Dbuf {b3:#x}")
    fam[base] = fam.get(base, 0) + 1
print("families (voices found): " + ", ".join(f"{k} x{v}" for k, v in sorted(fam.items())))
