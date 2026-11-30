"""Hold-H horn, step 1: what each horn clip IS. Decodes Hrn01..11 (via horn_env.decode = Windows ACM, like the game),
finds the steady stretch (20 ms RMS within 2 dB of its median), and the tones in it (FFT peaks), so a loop can be
cut from a steady part. Prints, writes nothing."""
import glob
import os
import sys

import numpy as np

sys.path.insert(0, r"D:/Projects Overflow/City Racing Work/investigations/2026-11-12-panel")
sys.argv = [sys.argv[0]]
import importlib.util

spec = importlib.util.spec_from_file_location("he", r"D:/Projects Overflow/City Racing Work/investigations/2026-11-12-panel/horn_env.py")
src = open(spec.origin, encoding="utf-8").read().split("for f in sorted(")[0]
ns = {}
exec(compile(src, spec.origin, "exec"), ns)
decode = ns["decode"]

for f in sorted(glob.glob(r"D:/Projects Overflow/City Racing Work/extracted/**/Hrn*.wav", recursive=True)):
    s, sr = decode(open(f, "rb").read())
    x = np.asarray(s, dtype=np.float64)
    w = sr // 50
    rms = np.array([np.sqrt(np.mean(x[i:i + w] ** 2)) + 1e-9 for i in range(0, len(x) - w, w)])
    db = 20 * np.log10(rms / rms.max())
    loud = db > -12
    med = np.median(db[loud])
    steady = np.abs(db - med) < 2.0
    # longest steady run
    best, cur, start, bs = 0, 0, 0, 0
    for i, v in enumerate(steady):
        cur = cur + 1 if v else 0
        if cur == 1:
            start = i
        if cur > best:
            best, bs = cur, start
    a, b = bs * w, (bs + best) * w
    seg = x[a:b] * np.hanning(b - a) if b - a > 256 else x[:4096]
    spec_ = np.abs(np.fft.rfft(seg, 1 << 16))
    fr = np.fft.rfftfreq(1 << 16, 1 / sr)
    m = (fr > 150) & (fr < 3000)
    pk = []
    sp = spec_.copy()
    sp[~m] = 0
    for _ in range(4):
        k = int(np.argmax(sp))
        if sp[k] < spec_[m].max() * 0.15:
            break
        pk.append((fr[k], 20 * np.log10(sp[k] / spec_[m].max())))
        sp[max(0, k - 40):k + 40] = 0
    tones = ", ".join(f"{hz:.0f} Hz ({d:+.0f} dB)" for hz, d in sorted(pk))
    print(f"{os.path.basename(f)} {sr} Hz {len(x)/sr:.2f}s  loud {loud.sum()*w/sr:.2f}s  "
          f"steady {a/sr:.2f}..{b/sr:.2f}s ({(b-a)/sr:.2f}s)  tones: {tones}")
