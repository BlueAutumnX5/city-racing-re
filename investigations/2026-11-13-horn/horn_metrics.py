r"""Hold-H horn v2: the yardsticks, shared by horn_build (choosing the best of many loops) and horn_qa (the gates), so
both measure the same way. Every one compares against the horn's OWN behaviour (its natural dips, its own presses),
because a horn is not a clean tone: two-tone horns beat, buzzy horns are half noise (horn_synth / README history)."""
import numpy as np

import horn_anatomy as an

SR = 22050


def third_octave_shape(segs, n):
    """1/3-octave shape (dB under the loudest band), Welch over Hann frames of n samples from every segment"""
    frames = [g[i:i + n] for g in segs for i in range(0, len(g) - n + 1, n // 2)]
    sp = np.mean([np.abs(np.fft.rfft(f * np.hanning(n))) ** 2 for f in frames], axis=0)
    fr = np.fft.rfftfreq(n, 1 / SR)
    out, f = [], 100.0
    while f < 8000:
        m = (fr >= f / 2 ** (1 / 6)) & (fr < f * 2 ** (1 / 6))
        out.append(10 * np.log10(np.mean(sp[m]) + 1e-12) if m.any() else -120.0)
        f *= 2 ** (1 / 3)
    out = np.array(out)
    return out - out.max()


def frame_for(segs):
    return min(4096, 1 << int(np.log2(min(len(g) for g in segs))))


def colour(loop, src):
    """(worst loud-band diff dB, worst quiet-band excess dB): loud = within 20 dB of the loudest band, against the
    pooled source within 2 dB; quiet (-20..-30) inside the span of the clip's own presses +-3 dB (+-4 with one)"""
    n = frame_for(src)
    ls, ss = third_octave_shape([loop], n), third_octave_shape(src, n)
    per = [third_octave_shape([g], n) for g in src]
    loud, quiet = ss > -20, (ss <= -20) & (ss > -30)
    tol = 3.0 if len(src) > 1 else 4.0
    ex = np.maximum(np.min(per, axis=0) - tol - ls, ls - np.max(per, axis=0) - tol)[quiet]
    return float(np.max(np.abs(ls - ss)[loud])), (float(np.max(ex)) if len(ex) else -99.0)


def dip(win, ctx):
    """the deepest 2 ms level in `win` against the level of `ctx` (dB)"""
    h = int(0.002 * SR)
    e = [np.sqrt(np.mean(win[i:i + h] ** 2)) for i in range(0, len(win) - h + 1, h // 2)]
    return 20 * np.log10(min(e) / (np.sqrt(np.mean(ctx ** 2)) + 1e-9) + 1e-12)


def natural_dips(x, a, b, w):
    return [dip(x[q:q + w], x[q - w:q + 2 * w]) for q in range(a + w, b - 2 * w, 7)]


def loop_dips(loop, w):
    L = np.tile(loop, 2)
    return [dip(L[q:q + w], L[q - w:q + 2 * w]) for q in range(w, len(loop) + w, 7)]


def dip_excess(d, nat):
    """how far the joints dip beyond the horn by itself: (1st percentile excess, worst excess), dB (<= 0 = no deeper)"""
    return float(np.percentile(nat, 1) - np.percentile(d, 1)), float(min(nat) - min(d))


def rms_db(x, ms=5):
    h = int(ms / 1000 * SR)
    return np.array([20 * np.log10(np.sqrt(np.mean(x[i:i + h] ** 2)) + 1e-9) for i in range(0, len(x) - h, h)])


def hp_frames(x):
    k = np.fft.rfft(x)
    k[np.fft.rfftfreq(len(x), 1 / SR) < 5000] = 0
    y = np.fft.irfft(k, len(x))
    h = int(0.002 * SR)
    return np.array([np.sum(y[i:i + h] ** 2) for i in range(0, len(y) - h, h)])


def steps(x):
    """10 ms pitch steps (%), the tracker's octave / third flips on two-tone horns left out"""
    f = an.f0_track(x, SR)
    f = f[f[:, 1] > 0.4, 0]
    r = f[1:] / f[:-1] if len(f) > 2 else np.ones(1)
    r = r[(r > 0.9) & (r < 1.1)]
    return np.abs(r - 1) * 100 if len(r) else np.zeros(1)


def pitch_fair(loop, src):
    """(loop, source): the largest pitch step in windows of the SOURCE's length - the median over the loop's windows
    against the source's own (a maximum grows with the number of measurements: a 1.8 s loop against a 0.1 s source
    is not a fair contest)"""
    m = max(len(g) for g in src)
    s_src = max(float(np.max(steps(g))) for g in src)
    L = np.tile(loop, 2)
    wins = [float(np.max(steps(L[i:i + m]))) for i in range(0, len(loop), max(1, m // 2))]
    return float(np.median(wins)), s_src
