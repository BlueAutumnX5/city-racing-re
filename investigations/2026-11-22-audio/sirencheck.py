"""sirencheck.py - READ-ONLY: is Plc01..12 a siren or a voice? Decodes each MP3-in-WAV from SD.pak with Windows' ACM
decoder (as mp3wav.acm_check, whole file) and tracks, per 50 ms: loudness and the strongest pitch. A siren = one
tone, always on, sweeping smoothly; speech = gaps and a jumpy pitch. Also writes the PCM WAVs to wavs\plc\ so they
can be listened to."""
import ctypes
import os
import struct
import sys

import numpy as np

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak  # noqa: E402
from mp3wav import WFX, HDR  # noqa: E402

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "wavs", "plc")
os.makedirs(OUT, exist_ok=True)
ents = crpak.read_index(crpak.GAME_DATA + r"\SD.hdr")[0]
pak = open(crpak.GAME_DATA + r"\SD.pak", "rb").read()
acm = ctypes.WinDLL("msacm32")


def decode(w):
    fmt_at = w.index(b"fmt ") + 8
    src = WFX.from_buffer_copy(w[fmt_at:fmt_at + 30])
    dst = WFX(1, src.ch, src.sr, src.sr * src.ch * 2, src.ch * 2, 16, 0)
    has = ctypes.c_void_p()
    if acm.acmStreamOpen(ctypes.byref(has), None, ctypes.byref(src), ctypes.byref(dst), None, None, None, 0):
        return None, 0, 0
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
    return np.frombuffer(dbuf.raw[:n], dtype="<i2").astype(np.float32), src.sr, src.ch


for name, size, off in ents:
    base = name.split("/")[-1]
    if not (base.startswith("Plc") or base in ("R0F.wav", "Hrn01.wav", "MS01.wav")):
        continue
    pcm, sr, ch = decode(pak[off:off + size])
    if pcm is None or not len(pcm):
        print(base, "decode failed")
        continue
    if ch == 2:
        pcm = pcm.reshape(-1, 2).mean(axis=1)
    with open(os.path.join(OUT, base), "wb") as f:
        raw = pcm.astype("<i2").tobytes()
        f.write(b"RIFF" + struct.pack("<I", 36 + len(raw)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, sr, sr * 2, 2, 16)
                + b"data" + struct.pack("<I", len(raw)) + raw)
    hop = int(sr * 0.05)
    frames = [pcm[i:i + hop] for i in range(0, len(pcm) - hop, hop)]
    rms = np.array([20 * np.log10(np.sqrt(np.mean(fr * fr)) + 1e-3) for fr in frames])
    pitch = []
    win = np.hanning(hop)
    for fr in frames:
        spec = np.abs(np.fft.rfft(fr * win))
        freqs = np.fft.rfftfreq(hop, 1 / sr)
        band = (freqs > 150) & (freqs < 4000)
        pitch.append(freqs[band][np.argmax(spec[band])])
    pitch = np.array(pitch)
    loud = rms > rms.max() - 25
    gaps = int(np.sum(~loud))
    jumps = np.abs(np.diff(pitch[loud])) if loud.sum() > 2 else np.array([0.0])
    smooth = float(np.median(jumps))
    kind = "SIREN-like (always on, smooth tone)" if gaps <= len(frames) * 0.05 and smooth < 60 else "VOICE-like (gaps / jumpy pitch)"
    print(f"{base:10s} {len(pcm) / sr:5.2f} s  quiet frames {gaps:3d}/{len(frames):3d}  pitch {np.percentile(pitch[loud], 10):5.0f}"
          f"-{np.percentile(pitch[loud], 90):5.0f} Hz  median step {smooth:5.0f} Hz  -> {kind}")
print("PCM copies in", OUT)
