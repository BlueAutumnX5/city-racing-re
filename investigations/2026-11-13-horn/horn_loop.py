r"""Hold-H horn, step 2: cut a seamless loop from a steady stretch of a horn clip, and render previews.

loop(x, sr, a0, a1): inside the steady stretch a0..a1 (s), the loop length L (>= 0.15 s) and start whose 12 ms window
after the loop end matches the window after its start best (normalised correlation), both ends on rising zero
crossings, then a 12 ms equal-power crossfade of the tail into the head, so the joint has no click and no phase jump.
Previews (16-bit mono 22050 WAV, written to the work folder `Horn previews\`): per candidate, a 0.15 s tap and a 1.5 s
hold, as the DLL would play them: loop from its start, 20 ms rise, release = 45 ms fall.
"""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = os.path.abspath(os.path.join(HERE, "..", ".."))
src = open(os.path.join(WORK, "investigations", "2026-11-12-panel", "horn_env.py"), encoding="utf-8").read()
ns = {}
exec(compile(src.split("for f in sorted(")[0], "horn_env", "exec"), ns)
decode = ns["decode"]
AUD = os.path.join(WORK, "extracted", "SD", "files", "Data", "Audio")

RISE, FALL, XF = 0.020, 0.045, 0.012


def clip(n):
    s, sr = decode(open(os.path.join(AUD, f"Hrn{n:02d}.wav"), "rb").read())
    return np.asarray(s, dtype=np.float64), sr


def rising_zero(x, i, span):
    """the rising zero crossing nearest i within +-span samples"""
    lo, hi = max(1, i - span), min(len(x) - 1, i + span)
    z = [k for k in range(lo, hi) if x[k - 1] < 0 <= x[k]]
    return min(z, key=lambda k: abs(k - i)) if z else i


def loop(x, sr, a0, a1, min_len=0.15):
    a0, a1 = int(a0 * sr), int(a1 * sr)
    w = int(XF * sr)
    best = (-2.0, 0, 0)
    for a in range(a0, a0 + int(0.05 * sr), 7):
        a = rising_zero(x, a, 40)
        head = x[a:a + w]
        for L in range(int(min_len * sr), a1 - a - w):
            tail = x[a + L:a + L + w]
            c = float(np.dot(head, tail) / (np.linalg.norm(head) * np.linalg.norm(tail) + 1e-9))
            if c > best[0]:
                best = (c, a, L)
    c, a, L = best
    seg = x[a:a + L].copy()
    # crossfade: the loop's last w samples blend into the w samples that PRECEDE its head in the clip (those run
    # naturally into seg[0]); linear, because the two match (c near 1), so the level stays flat across the joint
    assert a >= w
    t = np.linspace(0, 1, w)
    seg[-w:] = seg[-w:] * (1 - t) + x[a - w:a] * t
    return seg, c, a / sr, L / sr


def play(seg, sr, held):
    """what the DLL plays: the loop from its start for `held` s, 20 ms rise, then a 45 ms fall"""
    n = int((held + FALL) * sr)
    out = np.resize(seg, n)
    env = np.ones(n)
    r = int(RISE * sr)
    env[:r] = np.linspace(0, 1, r)
    h, f = int(held * sr), int(FALL * sr)
    env[h:h + f] = np.linspace(1, 0, f)[:n - h]
    return out * env


def wav(path, x, sr):
    pk = np.max(np.abs(x)) or 1
    pcm = np.clip(x / pk * 26000, -32768, 32767).astype("<i2").tobytes()
    with open(path, "wb") as f:
        f.write(b"RIFF" + struct.pack("<I", 36 + len(pcm)) + b"WAVEfmt " +
                struct.pack("<IHHIIHH", 16, 1, 1, sr, sr * 2, 2, 16) + b"data" + struct.pack("<I", len(pcm)) + pcm)


def seam_jump(seg):
    """the biggest sample step at the loop joint vs the biggest step inside the loop (1 or less = no click)"""
    d = np.abs(np.diff(seg))
    return abs(seg[0] - seg[-1]) / (d.max() or 1)


CANDIDATES = {7: (0.32, 1.14), 6: (0.86, 1.46), 5: (0.68, 1.44), 3: (0.46, 0.66), 1: (0.34, 0.46)}

if __name__ == "__main__":
    out = os.path.join(WORK, "Horn previews")
    os.makedirs(out, exist_ok=True)
    for n, (a0, a1) in CANDIDATES.items():
        x, sr = clip(n)
        seg, c, at, L = loop(x, sr, a0, a1, min_len=min(0.15, (a1 - a0) * 0.6))
        print(f"Hrn{n:02d}: loop {at:.3f}s + {L:.3f}s  match {c:.4f}  seam step {seam_jump(seg):.2f} x max step")
        np.save(os.path.join(HERE, f"loop{n:02d}.npy"), seg)
        sil = np.zeros(int(0.4 * sr))
        wav(os.path.join(out, f"Hrn{n:02d} tap then hold.wav"),
            np.concatenate([play(seg, sr, 0.15), sil, play(seg, sr, 1.5), sil]), sr)
        wav(os.path.join(out, f"Hrn{n:02d} original clip.wav"), x, sr)
    sys.exit(0)
