"""Envelope of the game's horn clips Hrn01..11 (decoded through Windows' ACM like the game), 100 ms bins."""
import ctypes, glob, os, struct, sys
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import mp3wav as m
acm = ctypes.WinDLL("msacm32")
def decode(w):
    fa = w.index(b"fmt ") + 8
    src = m.WFX.from_buffer_copy(w[fa:fa + 30])
    dst = m.WFX(1, src.ch, src.sr, src.sr * src.ch * 2, src.ch * 2, 16, 0)
    has = ctypes.c_void_p()
    assert not acm.acmStreamOpen(ctypes.byref(has), None, ctypes.byref(src), ctypes.byref(dst), None, None, None, 0)
    da = w.index(b"data") + 8
    n = struct.unpack_from("<I", w, da - 4)[0]
    chunk = w[da:da + n]
    sbuf = ctypes.create_string_buffer(chunk, len(chunk))
    dbuf = ctypes.create_string_buffer(src.sr * 2 * 12)
    h = m.HDR(ctypes.sizeof(m.HDR), 0, 0, ctypes.cast(sbuf, ctypes.c_void_p), len(chunk), 0, 0,
              ctypes.cast(dbuf, ctypes.c_void_p), len(dbuf), 0, 0)
    acm.acmStreamPrepareHeader(has, ctypes.byref(h), 0); acm.acmStreamConvert(has, ctypes.byref(h), 0x20)
    pcm = h.cbDstLengthUsed
    acm.acmStreamUnprepareHeader(has, ctypes.byref(h), 0); acm.acmStreamClose(has, 0)
    return struct.unpack(f"<{pcm // 2}h", dbuf.raw[:pcm]), src.sr
for f in sorted(glob.glob(r"D:/Projects Overflow/City Racing Work/extracted/**/Hrn*.wav", recursive=True)):
    s, sr = decode(open(f, "rb").read())
    b = sr // 10
    env = [max((abs(x) for x in s[i:i + b]), default=0) for i in range(0, len(s), b)]
    pk = max(env) or 1
    line = "".join(" .:-=+*#%@"[min(9, int(9 * e / pk))] for e in env)
    print(f"{os.path.basename(f)} {len(s)/sr:4.2f}s |{line}|")
