"""A at 50 % damage as dark as the original at 50 % (player 2026-11-13 night): peak darkness of the column
(1 - prod(1 - cov) on the centre line, the sketch's blend) for the original vs A with a darkness factor k."""
import numpy as np
import engine_smoke_preview as P

def peak(opt, d):
    ps, life, every = P.puffs(opt, d)
    y = np.linspace(0, 16, 1601)
    keep = np.ones_like(y)
    for py, s, a, g in ps:
        keep *= 1 - a * np.exp(-2.2 * (y - py) ** 2 / max(s, 0.05) ** 2)
    return 1 - keep.min()

O = {o["key"]: o for o in P.OPTIONS}
for d in (0.5, 0.75, 1.0):
    print(f"d {d}: original {peak(O['stock'], d):.3f}  A(x0.5) {peak(O['A'], d):.3f}  now {peak(O['now'], d):.3f}")
target = peak(O["stock"], 0.5)
lo, hi = 0.0, 3.0
for _ in range(40):
    k = (lo + hi) / 2
    opt = dict(O["A"], alpha_x=k)
    (lo, hi) = (k, hi) if peak(opt, 0.5) < target else (lo, k)
print(f"target {target:.3f}: A needs darkness x{k:.3f} at 50 % (x0.5 at 100 %)")
