r"""Hold-H horn v2 (player 2026-11-13: "use all of the shipped horns ... all of it can loop cleanly ... do it slow ...
flawless. Then make 1 car with that 1 chosen horn"), step 1: the anatomy of Hrn01..08.

Per clip, in 10 ms frames: level (RMS dB), pitch (f0 by normalised autocorrelation, 120..1200 Hz, with its clarity),
and the honk segments (runs above -30 dB of the clip's peak, gaps < 40 ms bridged). Prints a compact timeline so the
attack / sustain / release of each honk can be chosen by evidence, and saves the decoded PCM as hornNN.npy."""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import horn_loop as hl

FR = 0.010


def f0_track(x, sr):
    """per 10 ms frame (40 ms window): (f0 Hz, clarity 0..1) from the normalised autocorrelation's best peak"""
    w, hop = int(0.040 * sr), int(FR * sr)
    lo, hi = int(sr / 1200), int(sr / 120)
    out = []
    for i in range(0, len(x) - w, hop):
        s = x[i:i + w] - np.mean(x[i:i + w])
        if np.sqrt(np.mean(s * s)) < 1e-3 * (np.max(np.abs(x)) + 1):
            out.append((0.0, 0.0))
            continue
        r = np.correlate(s, s, "full")[w - 1:]
        e = np.sqrt(np.cumsum(s[::-1] ** 2)[::-1] * np.sum(s * s)) + 1e-9   # energy of the overlapping parts
        nr = r / np.concatenate([[r[0]], e[1:]])
        k = lo + int(np.argmax(nr[lo:hi]))
        # the SHORTEST lag within 3 % of the best (an octave-down error otherwise wins on two-tone horns)
        for kk in range(lo, k):
            if nr[kk] > 0.97 * nr[k] and nr[kk] >= nr[kk - 1] and nr[kk] >= nr[kk + 1]:
                k = kk
                break
        # parabolic refinement
        a, b, c = nr[k - 1], nr[k], nr[k + 1]
        d = 0.5 * (a - c) / (a - 2 * b + c) if (a - 2 * b + c) != 0 else 0.0
        out.append((sr / (k + d), float(b)))
    return np.array(out)


def level(x, sr):
    hop = int(FR * sr)
    pk = np.max(np.abs(x)) or 1
    return np.array([20 * np.log10(np.sqrt(np.mean(x[i:i + hop] ** 2)) / pk + 1e-9) for i in range(0, len(x) - hop, hop)])


def honks(db, floor=-30.0, bridge=4):
    on = db > floor
    segs, i = [], 0
    while i < len(on):
        if on[i]:
            j = i
            while j < len(on) and (on[j] or (j + bridge < len(on) and on[j:j + bridge + 1].any())):
                j += 1
            segs.append((i, j))
            i = j
        else:
            i += 1
    return segs


if __name__ == "__main__":
    for n in range(1, 9):
        x, sr = hl.clip(n)
        np.save(os.path.join(HERE, f"horn{n:02d}.npy"), x)
        db = level(x, sr)
        f0 = f0_track(x, sr)
        segs = honks(db)
        print(f"=== Hrn{n:02d}  {len(x)/sr:.2f}s  peak {np.max(np.abs(x)):.0f}  honks: "
              + ", ".join(f"{a*FR:.2f}-{b*FR:.2f}s" for a, b in segs))
        a, b = segs[0][0], segs[-1][1]
        for i in range(a, min(b, len(f0)), 2):
            hz, cl = f0[i]
            bar = "#" * max(0, int((db[i] + 40) / 2))
            print(f"  {i*FR:5.2f}s {db[i]:6.1f} dB {hz:7.1f} Hz cl {cl:.2f} |{bar}")
