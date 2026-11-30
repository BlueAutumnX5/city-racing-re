r"""Hold-H horn v2, step 2: per shipped horn Hrn01..08, three parts cut from ONE honk of the clip:

  ATTACK   the honk's real onset, up to the start of its steady part (S0)
  SUSTAIN  SUS_S seconds of steady tone rebuilt from that honk's steady part [S0, S1) by WSOLA: grains of GRAIN s,
           each next grain taken along a random walk through the steady part and slid (+-SLIDE) to where its first
           XF s match the output's last XF s best (normalised correlation), then crossfaded (raised cosine). The first
           grain starts at S0, so ATTACK -> SUSTAIN is the clip itself (no joint); the end joins back to the start by
           the same matching against the samples that precede S0 in the clip. No fixed repeat rhythm, no click.
  RELEASE  from RL (a little before the steady part ends: room for the runtime match) to the honk's real end, down to
           -60 dB, 3 ms fade to zero.

Metrics against the honk's own steady part (printed; QA gate in horn_qa.py):
  join    the worst splice correlation / the material's own self-similarity at its best lag (1.0 = as good as the clip)
  flutter the std of the 5 ms RMS (dB) in the sustain vs in the steady part
  colour  the largest 1/3-octave level difference (dB) of the sustain vs the steady part, 100 Hz..8 kHz
  pitch   the largest 10 ms-to-10 ms f0 change in the sustain vs in the steady part (%)
  clicks  the largest 2 ms high-pass (> 5 kHz) energy in the sustain / the 99.9th percentile of the steady part's
Writes hornNN_parts.npz (attack, sustain, release, release lead-in length) for the DLL table builder.
"""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import horn_anatomy as an

SR = 22050
GRAIN, XF, SLIDE, SUS_S = 0.040, 0.012, 0.007, 2.0
LEAD = 0.030          # release lead-in: steady material before the decay, the runtime match slides inside it
SEED = 20261113

# per clip: the honk used (index into the anatomy's honks), chosen from the timelines (anatomy.txt): the longest
# steady honk
HONK = {1: 1, 2: 0, 3: 1, 4: 0, 5: 2, 6: 1, 7: 0, 8: 1}   # 07: its tap + long press are one honk (gap < 40 ms)
LOOP_IN = 0.024    # the loop's start this far into the steady part (closing jump: >= 2 waves of room)
CLOSE_S = 0.4     # the loop's closing cut is searched over the sustain's last this many seconds
LATE_FRAC = 0.5   # the loop's source: the steady part's later half ...
SHORT_S = 0.20    # ... or all of it when it is shorter than this (01 / 02 / 03 / 04 barely drift)
XF_SHORT = 0.007  # their crossfade
GUARD = 0.015     # the steady part's last 15 ms are kept out of the loop (they lead into the decay)
JUMP_P = 0.3      # chance per grain of a jump even when the walk could go straight on


def steady_part(x, n):
    """[S0, S1) samples: the frames of the chosen honk whose level is within 3 dB of the honk's median top level
    and whose 40 ms spectrum correlates > 0.85 with the honk's median spectrum; the longest such run"""
    db = an.level(x, SR)
    segs = an.honks(db)
    a, b = segs[HONK[n]]
    hop, w = int(an.FR * SR), 1024
    specs = []
    for i in range(a, b):
        s = x[i * hop:i * hop + w]
        specs.append(np.abs(np.fft.rfft(s * np.hanning(len(s)), w)) if len(s) == w else np.zeros(w // 2 + 1))
    specs = np.log10(np.array(specs) + 1)
    top = np.median(db[a:b][db[a:b] > np.max(db[a:b]) - 6])
    ref = np.median(specs[(db[a:b] > top - 3)], axis=0)
    ok = [(abs(db[a + k] - top) < 3.0 and np.corrcoef(specs[k], ref)[0, 1] > 0.85) for k in range(b - a)]
    best, cur, st, bs = 0, 0, 0, 0
    for k, v in enumerate(ok):
        cur = cur + 1 if v else 0
        if cur == 1:
            st = k
        if cur > best:
            best, bs = cur, st
    return (a + bs) * hop, (a + bs + best) * hop, a * hop, b * hop


def ncorr(p, q):
    return float(np.dot(p, q) / (np.linalg.norm(p) * np.linalg.norm(q) + 1e-9))


def best_slide(target, src, q, lo, hi, need):
    """the q' in [q - SLIDE, q + SLIDE] (with q'..q'+need inside lo..hi) whose src[q':q'+len(target)] matches target
    best"""
    s, w = int(SLIDE * SR), len(target)
    cands = range(max(lo, q - s), max(max(lo, q - s), min(hi - need, q + s)) + 1)
    sc = [ncorr(target, src[c:c + w]) for c in cands]
    k = int(np.argmax(sc))
    return list(cands)[k], sc[k]


def fade(n):
    return 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, n))      # 0 -> 1, raised cosine


def match_all(target, x, lo, hi):
    """normalised correlation of target with x[c:c+len(target)] for every c in lo..hi"""
    w = len(target)
    seg = x[lo:hi + w]
    num = np.correlate(seg, target, "valid")
    e = np.sqrt(np.maximum(np.convolve(seg * seg, np.ones(w), "valid"), 0))
    return num / (e * np.linalg.norm(target) + 1e-9)


def xf_for(n):
    """the crossfade: XF, or XF_SHORT for a steady part under SHORT_S (01 / 02 / 04: 3 waves of a 415 Hz horn)"""
    return int((XF if n >= SHORT_S * SR else XF_SHORT) * SR)


def sustain(x, s0, s1, rng, s_lo):
    """straight on through the steady part (no joint at all) until its end or a random jump; a jump goes to one of
    the places in the WHOLE steady part whose waves match the output's tail best (within 0.02 of the best), at least a
    grain away from where the walk was, crossfaded over XF"""
    w = xf_for(s1 - s_lo)
    g = max(min(int(GRAIN * SR), (s1 - s0) // 4), 3 * w)   # short steady parts: shorter grains (>= 3 crossfades)
    out = list(x[s0:s0 + g])
    pos = s0 + g
    joins = []
    target_len = int(SUS_S * SR)
    while len(out) < target_len:
        if pos + g <= s1 and rng.random() > JUMP_P:
            out += list(x[pos:pos + g])
            pos += g
            continue
        tail = np.array(out[-w:])
        idx = np.arange(s0, s1 - g + 1)
        sc = match_all(tail, x, s0, s1 - g)
        good = sc >= sc.max() - 0.02
        far = good & (np.abs(idx - (pos - w)) > g)      # somewhere else, if somewhere else is as good
        pool = idx[far] if far.any() else idx[good]
        c = int(rng.choice(pool))
        f = fade(w)
        out[-w:] = list(tail * (1 - f) + x[c:c + w] * f)
        out += list(x[c + w:c + g])
        pos = c + g
        joins.append(float(sc[c - s0]))
    # the loop closes with one last jump into the steady tone just BEFORE the loop's start (s_lo..s0): the output then
    # ends on x[c..s0), which runs on into its own first sample x[s0] as in the clip. The tone drifts as a horn is
    # held (06: -0.7 % pitch), so the cut is the place in the output's last CLOSE_S seconds whose tail matches that
    # early tone best (some of the walk's grains there are early tone)
    out = np.array(out)
    best = (-2.0, 0, 0)
    for t in range(len(out) - int(CLOSE_S * SR), len(out) + 1, 3):
        sc = match_all(out[t - w:t], x, s_lo, s0 - w)
        k = int(np.argmax(sc))
        if sc[k] > best[0]:
            best = (float(sc[k]), t, s_lo + k)
    score, t, c = best
    for dt in (-2, -1, 1, 2):                         # the stride-3 search, refined
        sc = match_all(out[t + dt - w:t + dt], x, s_lo, s0 - w)
        if sc.max() > score:
            score, t, c = float(sc.max()), t + dt, s_lo + int(np.argmax(sc))
    out = list(out[:t])
    tail = np.array(out[-w:])
    f = fade(w)
    out[-w:] = list(tail * (1 - f) + x[c:c + w] * f)
    out += list(x[c + w:s0])
    joins.append(score)
    return np.array(out), joins


def self_similarity(x, s0, s1, w):
    """the steady part's own best normalised correlation between a XF window and the same window one 'period' later
    (the best lag 2..15 ms): what a perfect splice can reach"""
    vals = []
    for p in range(s0, s1 - w - int(0.015 * SR), int(0.005 * SR)):
        vals.append(max(ncorr(x[p:p + w], x[p + L:p + L + w]) for L in range(int(0.002 * SR), int(0.015 * SR))))
    return float(np.median(vals))


def rms_db(x, ms=5):
    h = int(ms / 1000 * SR)
    return np.array([20 * np.log10(np.sqrt(np.mean(x[i:i + h] ** 2)) + 1e-9) for i in range(0, len(x) - h, h)])


def third_octaves(x, n=4096):
    """1/3-octave levels (dB), Welch: Hann frames of n samples (0.19 s), half overlap, averaged - the SAME resolution
    for a short source and a long loop (one FFT of each smeared a harmonic next to a band edge differently: 05's
    359 Hz overtone read as -12.6 dB in the 317 Hz band)"""
    hop = n // 2
    frames = [x[i:i + n] for i in range(0, max(1, len(x) - n + 1), hop)]
    sp = np.mean([np.abs(np.fft.rfft(f * np.hanning(len(f)), n)) ** 2 for f in frames], axis=0)
    fr = np.fft.rfftfreq(n, 1 / SR)
    out = []
    f = 100.0
    while f < 8000:
        m = (fr >= f / 2 ** (1 / 6)) & (fr < f * 2 ** (1 / 6))
        out.append(10 * np.log10(np.mean(sp[m]) + 1e-12))
        f *= 2 ** (1 / 3)
    return np.array(out)


def colour_diff(a, b):
    """the largest 1/3-octave difference over the bands within 30 dB of the loudest (near-empty bands: noise)"""
    n = min(4096, 1 << int(np.log2(min(len(a), len(b)))))   # one frame size for both, fitting the shorter
    ta, tb = third_octaves(a, n), third_octaves(b, n)
    ta, tb = ta - ta.max(), tb - tb.max()           # the shape, not the level (level: the flutter / volume checks)
    m = tb > -30
    return float(np.max(np.abs(ta - tb)[m]))


def hp_frames(x):
    k = np.fft.rfft(x)
    k[np.fft.rfftfreq(len(x), 1 / SR) < 5000] = 0
    y = np.fft.irfft(k, len(x))
    h = int(0.002 * SR)
    return np.array([np.sum(y[i:i + h] ** 2) for i in range(0, len(y) - h, h)])


def pitch_jumps(x):
    f = an.f0_track(x, SR)
    f = f[f[:, 1] > 0.4, 0]
    if len(f) < 3:
        return 0.0
    r = f[1:] / f[:-1]
    r = r[(r > 0.9) & (r < 1.1)]                  # octave/third flips of the tracker on two-tone horns are not jumps
    return float(np.max(np.abs(r - 1)) * 100) if len(r) else 0.0


def release(x, s1, hb):
    rl = s1 - int(LEAD * SR)
    db = rms_db(x[s1:], 5)
    pk = 20 * np.log10(np.max(np.abs(x)) + 1e-9)
    end = s1 + int(np.argmax(db < pk - 60) * 0.005 * SR) if np.any(db < pk - 60) else min(len(x), hb + int(0.2 * SR))
    end = max(end, hb)
    r = x[rl:end].copy()
    k = int(0.003 * SR)
    r[-k:] *= np.linspace(1, 0, k)
    return r, s1 - rl


def onset(x, s_lo):
    """the start of the press the steady part belongs to: back from s_lo while the 10 ms level stays above the
    steady level - 25 dB (07: its long press at 0.27 s, not the tap before it), 5 ms before that"""
    db = an.level(x, SR)
    hop = int(an.FR * SR)
    k = s_lo // hop
    top = np.median(db[k:k + 5])
    while k > 0 and db[k - 1] > top - 25:
        k -= 1
    return max(0, k * hop - int(0.005 * SR))


def head(x, on, l0):
    """the press as recorded, from its onset to the loop's start: the real attack and the horn settling"""
    h = x[on:l0].copy()
    k = int(0.002 * SR)
    h[:k] *= np.linspace(0, 1, k)
    return h


def metrics(x, s0, s1, sus, joins):
    st = x[s0:s1]
    ss = self_similarity(x, s0, s1, xf_for(s1 - s0))
    fl_src, fl_sus = np.std(rms_db(st)), np.std(rms_db(sus))
    col = colour_diff(sus, st)
    pj_src, pj_sus = pitch_jumps(st), pitch_jumps(np.tile(sus, 2))
    hp_s = hp_frames(st)
    clk = np.max(hp_frames(np.concatenate([sus, sus[:4410]]))) / (np.percentile(hp_s, 99.9) + 1e-9)
    return dict(join=min(joins) / ss, ss=ss, flutter=(fl_sus, fl_src), colour=col, pitch=(pj_sus, pj_src), clicks=clk)


def build(n, rng):
    """head / loop / release of horn n and where they came from"""
    x = np.load(os.path.join(HERE, f"horn{n:02d}.npy"))
    s_lo, s1, ha, hb = steady_part(x, n)
    s1 -= int(GUARD * SR)       # the last few ms run into the decay: material nothing else matches (08: 0.55 -> 0.96)
    # the loop is rebuilt from the LATE steady tone only (a held horn settles; its release is late tone too)
    ls = s_lo if s1 - s_lo < SHORT_S * SR else s_lo + int((1 - LATE_FRAC) * (s1 - s_lo))
    l0 = ls + int(LOOP_IN * SR)
    loop_, joins = sustain(x, l0, s1, rng, ls)
    on = onset(x, s_lo)
    hd = head(x, on, l0)
    rel, lead = release(x, s1 + int(GUARD * SR), hb)
    return dict(x=x, s_lo=s_lo, s1=s1, ls=ls, l0=l0, on=on, head=hd, loop=loop_, joins=joins, release=rel, lead=lead)


if __name__ == "__main__":
    rng = np.random.default_rng(SEED)
    for n in range(1, 9):
        b = build(n, rng)
        x, ls, s1 = b["x"], b["ls"], b["s1"]
        m = metrics(x, ls, s1, b["loop"], b["joins"])
        np.savez(os.path.join(HERE, f"horn{n:02d}_parts.npz"), head=b["head"], loop=b["loop"], release=b["release"],
                 lead=b["lead"])
        print(f"Hrn{n:02d}: press {b['on']/SR:.3f}s  steady {b['s_lo']/SR:.3f}-{s1/SR:.3f}s  loop from "
              f"{ls/SR:.3f}-{s1/SR:.3f}s  head {len(b['head'])/SR:.3f}s  loop {len(b['loop'])/SR:.3f}s "
              f"({len(b['joins'])} joins)  release {len(b['release'])/SR:.3f}s")
        print(f"        worst jump {min(b['joins'][:-1]):.3f}  closure {b['joins'][-1]:.3f}  (self-sim {m['ss']:.3f})  "
              f"flutter {m['flutter'][0]:.2f} dB (clip {m['flutter'][1]:.2f})  colour {m['colour']:.2f} dB  "
              f"pitch {m['pitch'][0]:.2f} % (clip {m['pitch'][1]:.2f})  clicks {m['clicks']:.2f}")
