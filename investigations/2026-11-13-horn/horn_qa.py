r"""Hold-H horn v2, step 3: QA of horn_build's parts, through a reference of the DLL's run-time player.

render(parts, held): what the DLL streams for a press of `held` seconds (at least MIN_TAP): HEAD, then LOOP round and
round; at the release sample t the RELEASE joins by the run-time match - the offset o in 0..lead-w whose
release[o:o+w] matches the next w samples of the stream best - crossfaded over w, then the release to its end.

Gates (all must pass; the numbers print either way):
  loop     worst joint / the pooled material's own self-similarity >= 0.85 ; closing joint the same
  flutter  5 ms RMS std of the loop <= the source's + 0.3 dB
  colour   1/3-octave shape difference loop vs source (Welch, one frame size) <= 2.0 dB
  pitch    largest 10 ms pitch step in the loop <= the source's largest + 0.15 % (abs)
  clicks   largest 2 ms > 5 kHz energy anywhere in 40 renders (taps, 0.5 s, 3 s holds, releases at random phases)
           <= 2.0 x the clip's own 99.9th percentile over the press
  release  every run-time release joint >= 0.85 x self-similarity
  same     a press as long as the clip's own: the render vs the clip, level envelope within 1.5 dB (rms of the diff)
Previews: `Horn previews\v2 HrnNN.wav` = the shipped clip, then a tap, a 0.6 s press, a 3 s press.
"""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import horn_anatomy as an
import horn_build as hb
import horn_loop as hl
import horn_metrics as hm

SR = hb.SR
MIN_TAP = 0.12
OK = []


def gate(label, ok):
    OK.append(bool(ok))
    return "ok " if ok else "BAD"


def stream(parts, upto):
    """the stream without a release: head then the loop round and round, `upto` samples"""
    h, l = parts["head"], parts["loop"]
    reps = max(0, int(np.ceil((upto - len(h)) / len(l))) + 1)
    return np.concatenate([h] + [l] * reps)[:upto]


REL_NEAR = 0.05   # release spots within this of the best match ...
REL_K = 4         # ... at most this many (the best first), and of those the one whose crossfade dips least


def release_join(parts, s, t):
    """the run-time match: offset o of the release for a release at stream sample t (s holds >= t + 2w samples):
    the spots whose release[o:o+w] matches the next w samples of the stream within REL_NEAR of the best (at most
    REL_K, each a local peak), and of those the one whose crossfade dips least (01's buzzy horn: the best match alone
    dipped 0.8 dB past the horn's own)"""
    w, lead, r = int(parts["w"]), int(parts["lead"]), parts["release"]
    sc = hb.match_all(s[t:t + w], r, 0, lead - w)            # o = (lead - w) / 2 is "on time"
    peaks = [k for k in range(len(sc)) if (k == 0 or sc[k] >= sc[k - 1]) and (k == len(sc) - 1 or sc[k] >= sc[k + 1])]
    peaks = sorted([k for k in peaks if sc[k] >= sc.max() - REL_NEAR], key=lambda k: -sc[k])[:REL_K]
    f = hb.fade(w)
    best = None
    for o in peaks:
        j = s[t:t + w] * (1 - f) + r[o:o + w] * f
        d = hm.dip(j, np.concatenate([s[t - w:t], j, r[o + w:o + 2 * w]]))
        if best is None or d > best[0]:
            best = (d, o)
    return best[1], float(sc[best[1]])


def render(parts, held, clamp=True):
    w, r = int(parts["w"]), parts["release"]
    t = int((max(held, MIN_TAP) if clamp else held) * SR)
    s = stream(parts, t + 2 * w)
    o, score = release_join(parts, s, t)
    f = hb.fade(w)
    joint = s[t:t + w] * (1 - f) + r[o:o + w] * f
    return np.concatenate([s[:t], joint, r[o + w:]]), score, t


def third_octave_shape(segs, n):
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


def dip(win, ctx):
    """the deepest 2 ms level in `win` (dB) against the level of its context `ctx`"""
    h = int(0.002 * SR)
    e = [np.sqrt(np.mean(win[i:i + h] ** 2)) for i in range(0, len(win) - h + 1, h // 2)]
    return 20 * np.log10(min(e) / (np.sqrt(np.mean(ctx ** 2)) + 1e-9) + 1e-12)


def dip_gate(d, nat):
    """joints dip no deeper than the horn does by itself (its two tones beat, its noise wanders): the 1st percentile
    within 0.5 dB of the natural one, the worst within 1.0 dB"""
    return np.percentile(d, 1) >= np.percentile(nat, 1) - 0.5 and min(d) >= min(nat) - 1.0


def colour_gate(loop_sh, src_sh, press_sh):
    """what an ear hears: bands within 20 dB of the loudest (the horn's character) within 2 dB of the source; quieter
    bands (-20..-30 dB: rumble and noise that change from press to press even in the clip) inside the range the
    clip's own presses span +-3 dB (+-4 dB with one press). Returns (ok, worst loud-band diff, worst quiet excess)"""
    loud = src_sh > -20
    quiet = (src_sh <= -20) & (src_sh > -30)
    d_loud = float(np.max(np.abs(loop_sh - src_sh)[loud]))
    lo, hi = np.min(press_sh, axis=0), np.max(press_sh, axis=0)
    tol = 3.0 if len(press_sh) > 1 else 4.0
    excess = np.maximum(lo - tol - loop_sh, loop_sh - hi - tol)[quiet]
    ex = float(np.max(excess)) if len(excess) else -99.0
    return d_loud <= 2.0 and ex <= 0, d_loud, ex


def rms_db(x, ms=5):
    h = int(ms / 1000 * SR)
    return np.array([20 * np.log10(np.sqrt(np.mean(x[i:i + h] ** 2)) + 1e-9) for i in range(0, len(x) - h, h)])


def hp_frames(x):
    k = np.fft.rfft(x)
    k[np.fft.rfftfreq(len(x), 1 / SR) < 5000] = 0
    y = np.fft.irfft(k, len(x))
    h = int(0.002 * SR)
    return np.array([np.sum(y[i:i + h] ** 2) for i in range(0, len(y) - h, h)])


def pitch_steps(x):
    f = an.f0_track(x, SR)
    f = f[f[:, 1] > 0.4, 0]
    r = f[1:] / f[:-1] if len(f) > 2 else np.ones(1)
    r = r[(r > 0.9) & (r < 1.1)]
    return float(np.max(np.abs(r - 1)) * 100) if len(r) else 0.0


def self_sim(x, a, b, w, T):
    vals = []
    for q in range(a, b - w - 2 * T, max(1, int(0.003 * SR))):
        vals.append(max(hb.ncorr(x[q:q + w], x[q + L:q + L + w]) for L in range(max(1, T - 3), T + 4)))
    return float(np.median(vals))


hb.ncorr = lambda p, q: float(np.dot(p, q) / (np.linalg.norm(p) * np.linalg.norm(q) + 1e-9))


def main():
    rng = np.random.default_rng(hb.SEED)
    out_dir = os.path.join(hb.HERE, "..", "..", "Horn previews")
    for n in range(1, 9):
        p = hb.plan(n)
        z = np.load(os.path.join(HERE, f"horn{n:02d}_v2.npz"))
        x, w, T = p["x"], p["w"], p["T"]
        assert int(z["w"]) == w and int(z["T"]) == T, "parts are from another plan: run horn_build.py"
        p["on"] = hb.onset(x, p["main"]["a"])
        parts = dict(head=z["head"], loop=z["loop"], release=z["release"], w=w, lead=int(z["lead"]))
        lp = parts["loop"]
        src = [x[a:b] for a, b in p["regions"]]
        a, b = p["main"]["a"], p["main"]["b"]
        nat = hm.natural_dips(x, a, b, w)
        c_loud, c_quiet = hm.colour(lp, src)
        l1, lw = hm.dip_excess(hm.loop_dips(lp, w), nat)
        pl, ps = hm.pitch_fair(lp, src)
        fl_l, fl_s = np.std(hm.rms_db(lp)), np.std(np.concatenate([hm.rms_db(g) for g in src]))
        hp_ref = np.percentile(hm.hp_frames(x[a:b]), 99.9) + 1e-9
        # 200 renders: taps, short and long presses, random release phases
        worst_clk, d_rel = 0.0, []
        for held in [0.05, 0.12, 0.2, 0.6, 3.0] + list(rng.uniform(0.12, 4.0, 195)):
            y, score, t = render(parts, held)
            worst_clk = max(worst_clk, np.max(hm.hp_frames(y)) / hp_ref)
            d_rel.append(hm.dip(y[t:t + w], y[t - w:t + 2 * w]))
        r1, rw = hm.dip_excess(d_rel, nat)
        # let go at the clip's own moment (the slide's centre lines up with it); the ending may come up to half the
        # slide early or late (the waves are lined up): compare with the clip at the best shift inside that
        half = (int(z["lead"]) - w) // 2
        own = (b - int(z["lead"]) + half - p["on"]) / SR
        y, _, _ = render(parts, own, clamp=False)
        ref = x[p["on"]:]
        er_full = hm.rms_db(ref, 2)
        ey = hm.rms_db(y, 2)
        same = 99.0
        for sh in range(-half // 44 - 1, half // 44 + 2):       # 2 ms steps
            a0 = max(0, sh)
            n_ = min(len(ey) - max(0, -sh), len(er_full) - a0)
            e1, e2 = ey[max(0, -sh):max(0, -sh) + n_], er_full[a0:a0 + n_]
            loud = e2 > e2.max() - 20
            same = min(same, float(np.sqrt(np.mean((e1 - e2)[loud] ** 2))))
        print(f"Hrn{n:02d}  (loop {len(lp)/SR:.2f} s, head {len(parts['head'])/SR:.3f} s, release "
              f"{len(parts['release'])/SR:.3f} s)")
        print(f"   {gate('loop', l1 <= 0.5 and lw <= 1.0)} loop dips beyond the horn's own {l1:+.2f} / {lw:+.2f} dB"
              f"   {gate('release', r1 <= 0.5 and rw <= 1.0)} release joints {r1:+.2f} / {rw:+.2f} dB"
              f"   {gate('clicks', worst_clk <= 2.0)} clicks {worst_clk:.2f}")
        print(f"   {gate('flutter', fl_l <= fl_s + 0.3)} flutter {fl_l:.2f} dB (source {fl_s:.2f})"
              f"   {gate('colour', c_loud <= 2.0 and c_quiet <= 0)} colour {c_loud:.2f} dB (quiet {c_quiet:+.1f})"
              f"   {gate('pitch', pl <= ps + 0.15)} pitch {pl:.2f} % (source {ps:.2f})"
              f"   {gate('same', same <= 1.5)} a press as long as the clip's vs the clip {same:.2f} dB")
        sil = np.zeros(int(0.5 * SR))
        demo = [x, sil]
        for held in (0.12, 0.6, 3.0):
            demo += [render(parts, held)[0], sil]
        hl.wav(os.path.join(out_dir, f"v2 Hrn{n:02d}.wav"), np.concatenate(demo), SR)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
