r"""Hold-H horn, step 3: per-car previews for the options modal. A real horn's pitch follows the car (small cars' horns
are small and high, big old cars' low), so the clip-07 two-tone loop is re-pitched per model the way DirectSound
would (SetFrequency = resampling), and the Thunder-1960 gets the old single-tone low horn (clip 06).
Writes `Horn previews\Per car - NN Name.wav` (tap, then a 1.5 s hold) and `Per car - all 8.wav`."""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import horn_loop as hl

SR = 22050
# model: (name, clip, pitch)
CARS = {1: ("Galant S500", 7, 0.95), 2: ("Clio NSX", 7, 1.10), 3: ("Rover H1200", 7, 0.85),
        4: ("Cosmo R200", 7, 1.05), 5: ("Thunder-1960", 6, 1.00), 6: ("Accord Z8", 7, 1.15),
        7: ("Alpha GRX8", 7, 1.10), 8: ("Uber Atom-2000", 7, 1.05)}


def pitched(seg, k):
    """the loop played k times faster (DirectSound frequency x k), still seamless: resampled round the loop"""
    n = len(seg)
    m = int(round(n / k))
    t = np.arange(m) * (n / m)
    return np.interp(t, np.arange(n + 1), np.concatenate([seg, seg[:1]]))


if __name__ == "__main__":
    out = os.path.join(hl.WORK, "Horn previews")
    sil = np.zeros(int(0.4 * SR))
    every = []
    for n, (name, c, k) in CARS.items():
        seg = pitched(np.load(os.path.join(HERE, f"loop{c:02d}.npy")), k)
        x = np.concatenate([hl.play(seg, SR, 0.15), sil, hl.play(seg, SR, 1.5), sil])
        hl.wav(os.path.join(out, f"Per car - {n:02d} {name}.wav"), x, SR)
        every.append(np.concatenate([hl.play(seg, SR, 1.0), np.zeros(int(0.6 * SR))]))
        print(f"{n:02d} {name:15s} clip {c:02d} x{k:.2f}")
    hl.wav(os.path.join(out, "Per car - all 8.wav"), np.concatenate(every), SR)
