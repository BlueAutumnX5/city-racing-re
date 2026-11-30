r"""Hold-H horn v2 (player 2026-11-13: "use all of the shipped horns, and you make it so all of it can loop cleanly.
Just do it slow ... flawless. Then make 1 car with that 1 chosen horn"): HEAD / LOOP / RELEASE of Hrn01..08.

A held horn = one press of the clip's horn, played longer:
  HEAD     the clip from the onset of its longest press (07: the long press at 0.27 s, not the tap before it; 05: the
           long "Hoooonk" after "hok hok") into its steady tone, up to L0: the real attack and the horn settling.
  LOOP     ~SUS_S s of steady tone rebuilt from the clip's own steady material (WSOLA): straight on through it, and at a
           region's end or by chance (JUMP_P) a jump to one of the places whose waves match the output's last W
           samples best (within 0.02 of the best, preferring somewhere else), crossfaded (raised cosine) over W.
           Starts at L0 (so HEAD -> LOOP is the clip itself) and closes with a last jump into [LS, L0 - W) at the cut
           (searched over its last CLOSE_S s) that matches best: its end runs on into x[L0] as in the clip.
  RELEASE  from `lead` before the press's steady end to its real end, 3 ms fade: a release joins it by the same match
           at run time (the DLL), sliding inside the lead = W + max(1.5 T, 8 ms) + 2 ms (room to line the waves up, no
           more: a fixed 40 ms let the decay come 0..33 ms early), centred on the nominal moment.
The rules (all from measurements, horn_synth.py's history in README):
  * W = max(12 ms (7 ms for a short horn), 1.25 T), T = the horn's repeat period (two-tone horns: the PAIR's period,
    03 13.2 ms): a shorter joint matched one tone and broke the pair (03 lost 14 dB at 200 Hz).
  * a long press (steady >= LONG_S) loops from its LATER half (a held horn settles: 06 sags 0.7 %; its release is late
    tone too); a short horn pools every press of the clip with the same T (+-0.5 %) and level (+-1.5 dB) (01, 03, 04:
    two presses; 08's presses differ 1.6 % in pitch: not pooled).
  * steady = level within 3 dB of the press's top (a spectral test broke on two-tone beating), minus GUARD at the end
    (the last ms lead into the decay: 08's worst joint 0.55 -> 0.96) and SETTLE at the start (a press starts bright).
"""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import horn_anatomy as an
import horn_metrics as hm

SR = 22050
SUS_S, GRAIN, JUMP_P, CLOSE_S = 2.0, 0.040, 0.3, 0.4
XF_LONG, XF_SHORT = 0.012, 0.007
LONG_S, LATE_FRAC, GUARD = 0.30, 0.5, 0.015
SETTLE = 0.030       # a press starts BRIGHT (04: 1 kHz share -9 dB, settled -13..-19 dB): the loop's material begins
                     # this long into a press (the bright start is in the HEAD, as in the clip)
LEAD_T, SLIDE_MIN = 1.5, 0.008   # the release's lead-in: W + max(LEAD_T x T, SLIDE_MIN) + 2 ms (per horn); the
                                 # run-time slide is centred in it (the ending comes +-half the slide around on time)
SEED = 20261113
N_TRY = 12            # random walks per matching mode; the best measured loop is kept
SPLIT_HZ = 1500.0     # tone / buzz split for the "tonebuzz" match


def period(seg):
    """the repeat period in samples: the best autocorrelation lag 1/1200..1/60 s (overlap-normalised)"""
    s = seg - np.mean(seg)
    r = np.correlate(s, s, "full")[len(s) - 1:]
    lo, hi = int(SR / 1200), int(SR / 60)
    lags = np.arange(lo, hi)
    return int(lo + np.argmax(r[lo:hi] / (len(s) - lags)))


def presses(x):
    """per press (honk): its steady run (level within 3 dB of its top) as samples (a, b), level, period"""
    db = an.level(x, SR)
    hop = int(an.FR * SR)
    out = []
    for a, b in an.honks(db):
        top = np.median(db[a:b][db[a:b] > np.max(db[a:b]) - 6])
        ok = np.abs(db[a:b] - top) < 3
        best = cur = st = bs = 0
        for k, v in enumerate(ok):
            cur = cur + 1 if v else 0
            if cur == 1:
                st = k
            if cur > best:
                best, bs = cur, st
        s0, s1 = (a + bs) * hop, (a + bs + best) * hop
        out.append(dict(a=s0, b=s1, honk=(a * hop, b * hop), level=float(top), T=period(x[s0:s1])))
    return out


def onset(x, s_lo):
    """back from s_lo while the 10 ms level stays above the steady level - 25 dB, then 5 ms more"""
    db = an.level(x, SR)
    hop = int(an.FR * SR)
    k = s_lo // hop
    top = np.median(db[k:k + 5])
    while k > 0 and db[k - 1] > top - 25:
        k -= 1
    return max(0, k * hop - int(0.005 * SR))


def match_all(target, x, lo, hi):
    """normalised correlation of target with x[c:c+len(target)] for every c in lo..hi"""
    w = len(target)
    seg = x[lo:hi + w]
    num = np.correlate(seg, target, "valid")
    e = np.sqrt(np.maximum(np.convolve(seg * seg, np.ones(w), "valid"), 0))
    return num / (e * np.linalg.norm(target) + 1e-9)


def fade(n):
    return 0.5 - 0.5 * np.cos(np.linspace(0, np.pi, n))


def plan(n):
    x = np.load(os.path.join(HERE, f"horn{n:02d}.npy"))
    ps = presses(x)
    main = max(ps, key=lambda p: p["b"] - p["a"])
    T = main["T"]
    long_ = main["b"] - main["a"] >= LONG_S * SR
    w = int(max(XF_LONG if long_ else XF_SHORT, 1.25 * T / SR) * SR)
    g = int(GRAIN * SR)
    if long_:
        regions = [(main["a"] + int((1 - LATE_FRAC) * (main["b"] - main["a"])), main["b"] - int(GUARD * SR))]
        pooled = [main]
    else:
        pooled = [main] + [p for p in ps if p is not main and abs(p["T"] / T - 1) < 0.005
                           and abs(p["level"] - main["level"]) < 1.5]
        regions = [(p["a"] + int(SETTLE * SR), p["b"] - int(GUARD * SR)) for p in pooled]
    ls = regions[0][0]
    l0 = ls + w + 2 * T + int(0.002 * SR)            # the closing jump's room: >= 2 repeat periods
    g = max(min(g, (regions[0][1] - l0) // 2), 3 * w)
    lead = w + max(int(LEAD_T * T), int(SLIDE_MIN * SR)) + int(0.002 * SR)
    return dict(x=x, n=n, T=T, w=w, g=g, long=long_, regions=regions, ls=ls, l0=l0, main=main, pooled=len(pooled),
                lead=lead)


def split(x, fc=SPLIT_HZ):
    """x below / above fc (FFT brick wall; the parts add back to x exactly)"""
    k = np.fft.rfft(x)
    lo = k.copy()
    lo[np.fft.rfftfreq(len(x), 1 / SR) >= fc] = 0
    a = np.fft.irfft(lo, len(x))
    return a, x - a


def loop(p, rng, mode="full"):
    """mode "full": joints matched on the whole sound; "tonebuzz": on the tone (< SPLIT_HZ) and the buzz (above) each
    normalised, averaged - a buzzy horn's loud 2.9 kHz partial otherwise wins the match and its 415 Hz tone partly
    cancels in the crossfades (02: -4.2 dB). The output is built three times in step (whole, low, high: crossfades are
    linear), so the matched tail is the exact band of what was built."""
    x, w, g, regions, ls, l0 = p["x"], p["w"], p["g"], p["regions"], p["ls"], p["l0"]
    if mode == "tonebuzz":
        if "xa" not in p:
            p["xa"], p["xb"] = split(x)
        xa, xb = p["xa"], p["xb"]

        def score(o, oa, ob, lo, hi):
            return 0.5 * (match_all(np.asarray(oa[-w:]), xa, lo, hi) + match_all(np.asarray(ob[-w:]), xb, lo, hi))
    else:
        xa = xb = x

        def score(o, oa, ob, lo, hi):
            return match_all(np.asarray(o[-w:]), x, lo, hi)
    f = fade(w)

    def put(o, oa, ob, c, upto):
        """crossfade the tails into the source at c, then the source to `upto`"""
        for arr, src in ((o, x), (oa, xa), (ob, xb)):
            arr[-w:] = list(np.asarray(arr[-w:]) * (1 - f) + src[c:c + w] * f)
            arr += list(src[c + w:upto])

    out, oa, ob = list(x[l0:l0 + g]), list(xa[l0:l0 + g]), list(xb[l0:l0 + g])
    pos, cur = l0 + g, 0
    joins = []
    while len(out) < SUS_S * SR:
        if pos + g <= regions[cur][1] and rng.random() > JUMP_P:
            out += list(x[pos:pos + g])
            oa += list(xa[pos:pos + g])
            ob += list(xb[pos:pos + g])
            pos += g
            continue
        idx, sc, reg = [], [], []
        for r, (a, b) in enumerate(regions):
            if b - g >= a:
                idx.append(np.arange(a, b - g + 1))
                sc.append(score(out, oa, ob, a, b - g))
                reg.append(np.full(b - g + 1 - a, r))
        idx, sc, reg = np.concatenate(idx), np.concatenate(sc), np.concatenate(reg)
        good = sc >= sc.max() - 0.02
        far = good & ~((reg == cur) & (np.abs(idx - (pos - w)) <= g))
        pool = np.flatnonzero(far) if far.any() else np.flatnonzero(good)
        k = int(rng.choice(pool))
        c = int(idx[k])
        put(out, oa, ob, c, c + g)
        pos, cur = c + g, int(reg[k])
        joins.append(float(sc[k]))
    # the closing jump: the cut in the last CLOSE_S s (every 3rd sample, then refined) whose tail matches the tone
    # just before the loop's start best
    best = (-2.0, 0, 0)

    def at(t):
        sc = score(out[:t], oa[:t], ob[:t], ls, l0 - w)
        k = int(np.argmax(sc))
        return float(sc[k]), t, ls + k
    for t in range(len(out) - int(CLOSE_S * SR), len(out) + 1, 3):
        best = max(best, at(t))
    for dt in (-2, -1, 1, 2):
        if best[1] + dt <= len(out):
            best = max(best, at(best[1] + dt))
    sc_, t, c = best
    out, oa, ob = out[:t], oa[:t], ob[:t]
    put(out, oa, ob, c, l0)
    joins.append(sc_)
    return np.array(out), joins


def best_loop(p, seed):
    """N_TRY random walks x both matching modes; the one that measures best against the horn itself (colour of the
    loud bands, joint dips beyond the horn's own, fair pitch steps) - each term in units of its gate"""
    x, w = p["x"], p["w"]
    src = [x[a:b] for a, b in p["regions"]]
    nat = hm.natural_dips(x, p["main"]["a"], p["main"]["b"], w)
    best = None
    for mode in ("full", "tonebuzz"):
        for k in range(N_TRY):
            lp, joins = loop(p, np.random.default_rng(seed + k), mode)
            c_loud, c_quiet = hm.colour(lp, src)
            d1, dw = hm.dip_excess(hm.loop_dips(lp, w), nat)
            pl, ps = hm.pitch_fair(lp, src)
            cost = (max(c_loud, 1.0) / 2.0 + max(c_quiet + 3, 0) / 3 + max(d1, 0) / 0.5 + max(dw, 0) / 1.0
                    + max(pl - ps, 0) / 0.15)
            if best is None or cost < best[0]:
                best = (cost, lp, joins, mode, k, dict(colour=c_loud, quiet=c_quiet, dip1=d1, dipw=dw, pitch=(pl, ps)))
    return best


def head(p):
    on = onset(p["x"], p["main"]["a"])
    h = p["x"][on:p["l0"]].copy()
    k = int(0.002 * SR)
    h[:k] *= np.linspace(0, 1, k)
    return h, on


def release(p):
    """from the lead before the press's steady end to its real end: the first 10 ms frame 45 dB under the press's level,
    or the frame before the sound rises 3 dB over its lowest since the press (the NEXT press: 01 / 04 press first)"""
    x, b = p["x"], p["main"]["b"]
    rl = b - p["lead"]
    db = an.level(x, SR)                          # dB to the whole clip's peak, like the press's level
    hop = int(an.FR * SR)
    k, low = b // hop, 0.0
    low = db[k]
    while k + 1 < len(db):
        if db[k] < p["main"]["level"] - 45:
            break
        if db[k + 1] > low + 3 and k * hop > p["main"]["honk"][1] - hop:
            break
        k += 1
        low = min(low, db[k])
    r = x[rl:k * hop].copy()
    q = int(0.003 * SR)
    r[-q:] *= np.linspace(1, 0, q)
    return r


def build(n, rng=None):
    p = plan(n)
    cost, p["loop"], p["joins"], p["mode"], p["try"], p["scores"] = best_loop(p, SEED + 1000 * n)
    p["head"], p["on"] = head(p)
    p["release"] = release(p)
    return p


if __name__ == "__main__" and sys.argv[1:] == ["--release-only"]:
    # the loops (7 min to choose) stay; only the release parts and their lead are rebuilt
    for n in range(1, 9):
        p = plan(n)
        f = os.path.join(HERE, f"horn{n:02d}_v2.npz")
        z = dict(np.load(f))
        assert int(z["w"]) == p["w"] and int(z["T"]) == p["T"]
        z["release"], z["lead"] = release(p), p["lead"]
        np.savez(f, **z)
        print(f"Hrn{n:02d}: lead {1000*p['lead']/SR:.1f} ms, release {len(z['release'])/SR:.3f}s")
elif __name__ == "__main__":
    rng = np.random.default_rng(SEED)
    for n in range(1, 9):
        p = build(n, rng)
        np.savez(os.path.join(HERE, f"horn{n:02d}_v2.npz"), head=p["head"], loop=p["loop"], release=p["release"],
                 lead=p["lead"], w=p["w"], T=p["T"], mode=p["mode"])
        print(f"Hrn{n:02d}: T {1000*p['T']/SR:5.2f} ms  W {1000*p['w']/SR:4.1f} ms  {'long ' if p['long'] else 'short'} "
              f"{p['pooled']} press(es), regions " + ", ".join(f"{a/SR:.3f}-{b/SR:.3f}" for a, b in p["regions"])
              + f"  head {p['on']/SR:.3f}-{p['l0']/SR:.3f}s  loop {len(p['loop'])/SR:.2f}s ({len(p['joins'])} joins)  "
              f"release {len(p['release'])/SR:.3f}s")
        sc = p["scores"]
        print(f"        chosen: {p['mode']} walk {p['try']}  colour {sc['colour']:.2f} dB (quiet {sc['quiet']:+.1f})  "
              f"dips beyond the horn's own {sc['dip1']:+.2f} / {sc['dipw']:+.2f} dB  pitch {sc['pitch'][0]:.2f} % "
              f"(source {sc['pitch'][1]:.2f})")
