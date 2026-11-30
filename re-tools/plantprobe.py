r"""plantprobe.py - READ-ONLY: the trees and stones the place map generated in a running game / editor (2026-11-19),
to check what crworld's 'take a generated plant' reads: the field's lists (0x0263f328), each plant's matrix rows
(right, up, forward, position at +0x30), its position +0xa18, model numbers +0x9d4 / +0xc3c (-> Main%02dS%d.obj), the
model's box (+0x8a4 -> +0x25c min, +0x29c size), and its place-map cell (0x02505180) value / centre.
USAGE  py re-tools\plantprobe.py [how many to list]"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402

FIELD = 0x0263F328
PLACE = 0x02505180
MAP = 0x012D0CE0
P_ON = 0x114
KINDS = (("tree", FIELD + 0xCA4, FIELD + 0x1924, 0x14), ("stone", FIELD + 0x1930, FIELD + 0x25B0, 8))


def main():
    show = int(sys.argv[1]) if len(sys.argv) > 1 else 6
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    for name, lists, counts, field in KINDS:
        total, shown, bad_cell, bad_unit, bad_pos, models = 0, 0, 0, 0, 0, set()
        n_lists = min(p.u32(counts), 400)
        for i in range(n_lists):
            lst = p.u32(lists + 4 * i)
            if not lst:
                continue
            part = p.u32(lst + field)
            on = part not in (0, 0xFFFFFFFF) and p.u32(part + P_ON) != 0
            arr, n = p.u32(lst), p.u32(lst + 4)
            for k in range(min(n, 200)):
                o = p.u32(arr + 4 * k)
                if not o:
                    continue
                total += 1
                if not on:
                    continue
                shown += 1
                r, u, f, t = f3(o), f3(o + 0x10), f3(o + 0x20), f3(o + 0x30)
                pos = f3(o + 0xA18)
                a, b = p.u32(o + 0x9D4), p.u32(o + 0xC3C)
                models.add((a, b))
                lens = [math.sqrt(sum(c * c for c in v)) for v in (r, u, f)]
                if any(abs(L - 1) > 0.02 for L in lens):
                    bad_unit += 1
                if max(abs(t[j] - pos[j]) for j in range(3)) > 0.01:
                    bad_pos += 1
                col, row = int((t[0] + 1200) // 4), int((1200 - t[2]) // 4)
                v = p.read(PLACE + row * 600 + col, 1)[0]
                cx, cz = -1200 + (col + 0.5) * 4, 1200 - (row + 0.5) * 4
                kind_ok = (v >= 170) if name == "stone" else (85 <= v < 170)
                if not kind_ok:
                    bad_cell += 1
                if shown <= show:
                    m = p.u32(o + 0x8A4)
                    box = (f3(p.u32(m + 0x25C)), f3(p.u32(m + 0x29C))) if m else None
                    print(f"  {name} {o:#x}: Main{a:02d}S{b}  at ({t[0]:.2f}, {t[1]:.2f}, {t[2]:.2f})  cell ({col},{row}) value {v} "
                          f"centre ({cx:.1f}, {cz:.1f})  row lengths {[round(L, 3) for L in lens]}  f {tuple(round(c, 2) for c in f)}  "
                          f"box {tuple(tuple(round(c, 2) for c in x) for x in box) if box else None}")
        print(f"{name}s: {total} in the lists, {shown} shown (parts streamed in); models {sorted(models)}; "
              f"matrix not unit {bad_unit}, +0x30 != +0xa18 {bad_pos}, cell value not a {name} {bad_cell}\n")


if __name__ == "__main__":
    main()
