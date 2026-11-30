r"""siren_build.py - the police siren clips Hrn10 + Hrn11 (MP3-in-WAV in SD.pak) decoded with Windows' own ACM MP3
decoder (the codec the game's DirectMusic uses), as 16-bit mono 22050 Hz PCM for crdrive's per-car sirens
(2026-11-28, audio Stage 3; player's modal 2026-11-22: "each police car its own siren, following it").
Writes rust\crdrive\src\sirens.pcm (Hrn10 then Hrn11) + prints the offsets / lengths for siren_table in sirens.rs,
and wavs\Hrn10.wav / Hrn11.wav here to listen to. Read-only on the game."""
import ctypes
import os
import struct
import sys

import numpy as np

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
import crpak  # noqa: E402
from mp3wav import WFX, HDR  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
OUT_PCM = os.path.join(WORK, "rust", "crdrive", "src", "sirens.pcm")
acm = ctypes.WinDLL("msacm32")


def decode(w):
    fmt_at = w.index(b"fmt ") + 8
    src = WFX.from_buffer_copy(w[fmt_at:fmt_at + 30])
    dst = WFX(1, src.ch, src.sr, src.sr * src.ch * 2, src.ch * 2, 16, 0)
    has = ctypes.c_void_p()
    assert not acm.acmStreamOpen(ctypes.byref(has), None, ctypes.byref(src), ctypes.byref(dst), None, None, None, 0)
    data_at = w.index(b"data") + 8
    chunk = w[data_at:]
    sbuf = ctypes.create_string_buffer(chunk, len(chunk))
    dbuf = ctypes.create_string_buffer(src.sr * src.ch * 2 * 30)
    h = HDR(ctypes.sizeof(HDR), 0, 0, ctypes.cast(sbuf, ctypes.c_void_p), len(chunk), 0, 0,
            ctypes.cast(dbuf, ctypes.c_void_p), len(dbuf), 0, 0)
    acm.acmStreamPrepareHeader(has, ctypes.byref(h), 0)
    acm.acmStreamConvert(has, ctypes.byref(h), 0)
    n = h.cbDstLengthUsed
    acm.acmStreamUnprepareHeader(has, ctypes.byref(h), 0)
    acm.acmStreamClose(has, 0)
    return np.frombuffer(dbuf.raw[:n], dtype="<i2").copy(), src.sr, src.ch


def wav(path, x, sr):
    data = x.astype("<i2").tobytes()
    open(path, "wb").write(b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt " +
                           struct.pack("<IHHIIHH", 16, 1, 1, sr, sr * 2, 2, 16) + b"data" + struct.pack("<I", len(data)) + data)


ents = crpak.read_index(crpak.GAME_DATA + r"\SD.hdr")[0]
pak = open(crpak.GAME_DATA + r"\SD.pak", "rb").read()
os.makedirs(os.path.join(HERE, "wavs"), exist_ok=True)
clips = []
for want in ("Hrn10.wav", "Hrn11.wav"):
    name, size, off = next(e for e in ents if e[0].split("/")[-1] == want)
    pcm, sr, ch = decode(pak[off:off + size])
    assert sr == 22050 and ch == 1, (want, sr, ch)
    nz = np.nonzero(np.abs(pcm) > 64)[0]
    print(f"{want}: {len(pcm)} samples = {len(pcm) / sr:.3f} s, peak {int(np.abs(pcm).max())}, "
          f"first sound at {nz[0] / sr * 1000:.0f} ms, last at {(len(pcm) - nz[-1]) / sr * 1000:.0f} ms before the end")
    wav(os.path.join(HERE, "wavs", want), pcm, sr)
    clips.append(pcm)
blob = b"".join(c.astype("<i2").tobytes() for c in clips)
open(OUT_PCM, "wb").write(blob)
print(f"sirens.pcm {len(blob)} bytes; SIRENS = [(0, {len(clips[0])}), ({len(clips[0])}, {len(clips[1])})]")
