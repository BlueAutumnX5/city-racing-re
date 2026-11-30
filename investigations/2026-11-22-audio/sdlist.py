"""sdlist.py - READ-ONLY: every WAV in SD.pak grouped by family, with its format and length (the sound inventory,
2026-11-22). Uses crpak's index reader on the installed archive."""
import struct
import sys
from collections import defaultdict

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402

entries = crpak.read_index(crpak.GAME_DATA + r"\SD.hdr")[0]  # (entries, count)
pak = open(crpak.GAME_DATA + r"\SD.pak", "rb").read()


def wav_info(b):
    if b[:4] != b"RIFF" or b[8:12] != b"WAVE":
        return "not a WAV"
    o, fmt, data = 12, None, 0
    while o + 8 <= len(b):
        cid, sz = b[o:o + 4], struct.unpack_from("<I", b, o + 4)[0]
        if cid == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", b, o + 8)
        elif cid == b"data":
            data = sz
        o += 8 + sz + (sz & 1)
    if not fmt:
        return "no fmt"
    tag, ch, rate, bps_, align, bits = fmt
    secs = data / bps_ if bps_ else 0
    return f"{'PCM' if tag == 1 else f'tag{tag:#x}'} {ch}ch {rate} Hz {bits}b {secs:5.2f} s"


fam = defaultdict(list)
for e in entries:
    name, size, off = e[0], e[1], e[2]
    if isinstance(name, bytes):
        name = name.decode("latin-1")
    if not name.lower().endswith(".wav"):
        continue
    base = name.replace("\\", "/").split("/")[-1]
    key = name.replace("\\", "/").rsplit("/", 1)[0] + "/" + base.rstrip("0123456789.wavWAV")
    fam[key].append((base, wav_info(pak[off:off + size])))
for k in sorted(fam):
    items = fam[k]
    lens = [float(i[1].split()[-2]) for i in items if i[1].endswith(" s")]
    rng = f"{min(lens):.2f}-{max(lens):.2f} s" if lens else ""
    print(f"{k:34s} x{len(items):<3d} {rng:14s} e.g. {items[0][0]}: {items[0][1]}")
