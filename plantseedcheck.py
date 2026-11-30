r"""plantseedcheck.py - proof for racemod's `plantseed` extra (2026-11-20), in Unicorn, with the game's OWN code.

    plantseedcheck.py

The game's planting 0x0042e930(kind) runs for real: the stock image (racemod.BACKUP + modsect, hlsect, tallland) against the
same + plantseed. Real: the planting loop, the C runtime's srand 0x0054ab91 / rand 0x0054aba3 (their per-thread block comes
from a fake _getptd 0x00552b11 that returns one fixed block: the seed lives at +0x14 as in the game), GetExactAltitude
0x0042b9c0 on the map's heights (as tallcheck part C). Replaced: 0x00451520 (gets the part's lists ready: allocations only,
no rand) by `ret 8`, and the object maker CreateFieldObject 0x00450880 by a RECORDER that notes what it was asked to make
(kind, place, ground normal, the rand seed at that moment, the cell the loop is on) and then draws N rand() numbers through
the real rand before it returns. The real maker draws 2 numbers itself (a tree: model %3, variant &3; a rock: model, &1) and
its tree / rock set-up draws more (rock tilt, tree crown): the patterns below stand in for that count, and the claims for
the patched game hold for ANY count (0, 2, per object, or depending on the numbers drawn, which is how the real crown
shuffle behaves). The place maps and heights are the PLAYER's (RE install and the World Editor copy) and the factory map;
nothing is written anywhere.

  A  where things grow is unchanged: every kind (grass, trees, rocks) asks for the very same objects, at the same places
     with the same ground normals, in the same order, patched vs stock; the loop runs as many steps and ends with the same
     stack and registers.
  B  grass is untouched: every grass call sees the same rand seed patched vs stock, and the seed after the loop is the same.
  C  patched: every tree and rock starts from seed = mix(its cell), the cell the loop is on, and the same cell as the
     World Editor computes from the object's place (grasstool::cell_at).
  D  take a rock (its cell -> 0, as the editor's tool 4) / a tree (cell -> 42 grass) / plant a tree in an empty cell:
     patched, every OTHER tree and rock of the part starts from the same seed and draws the same numbers; stock, for
     contrast, the ones after it change (the bug the player saw: a neighbour rock purple -> yellow).
  E  the build: site and cave bytes, no other extra touches them, the editor exe's copy (viewerpatch .crvw) is the same code."""
import os
import struct
import sys

from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_ESI, UC_X86_REG_EBP, UC_X86_REG_EBX

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import crpak  # noqa: E402
import racemod  # noqa: E402
import tallcheck  # noqa: E402

DATA = [("factory", tallcheck.FACTORY_DATA),
        ("RE install", tallcheck.RE_DATA),
        ("World Editor copy", r"D:\Projects Overflow\City Racing Editor\Data")]
HEAP, STOP, THIS = tallcheck.HEAP, tallcheck.STOP, tallcheck.THIS
PLACE = 0x02505180
GETPTD, PREP, MAKER, PLANT = 0x00552B11, 0x00451520, 0x00450880, 0x0042E930
LOOP_NEXT, LOOP_END = 0x0042ED56, 0x0042ED7C
PTD = HEAP + 0x300000
NDRAW = HEAP + 0x301000
PART = HEAP + 0x310000
FAILS, RAN = [], []


def check(ok, what):
    print(("  PASS  " if ok else "  FAIL  ") + what)
    RAN.append(bool(ok))
    if not ok:
        FAILS.append(what)


def image(extra):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "tallland") + extra:
        for va, orig, new, _ in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def files(data_dir):
    e, _, p, _ = crpak.load_archive(data_dir, "World")
    f = {n: pl for (n, _, _), pl in zip(e, p)}
    return f["Data/Landscape/AltitudeMap.dat"], f["Data/Landscape/StaticObjectsPlaceMap.dat"]


def cell_at(x, z):
    """grasstool::cell_at (the World Editor's cell of a point)"""
    import math
    c, r = math.floor((x + 1200.0) / 4.0), math.floor((1200.0 - z) / 4.0)
    return r * 600 + c


PATTERNS = {
    "none": lambda kind, pos, seed: 0,
    "two": lambda kind, pos, seed: 2,
    "per object": lambda kind, pos, seed: 1 + (struct.unpack("<I", struct.pack("<f", pos[0] * 3.1 + pos[2]))[0] % 9),
    "by the numbers": lambda kind, pos, seed: 1 + ((seed >> 9) % 9),
}


class Planter:
    def __init__(self, exe, alt):
        self.E = tallcheck.Emu(exe)
        mu = self.mu = self.E.mu
        self.E.set_land(alt)
        mu.mem_write(THIS + 0x108, struct.pack("<II", 30, 20))   # cells per part side, parts per map side
        from keystone import Ks, KS_ARCH_X86, KS_MODE_32
        ks = Ks(KS_ARCH_X86, KS_MODE_32)
        mu.mem_write(GETPTD, bytes(ks.asm(f"mov eax, {PTD:#x}; ret", GETPTD)[0]))
        mu.mem_write(PREP, b"\xC2\x08\x00")
        rec = bytes(ks.asm(f"""
            mov ecx, dword ptr [{NDRAW:#x}]
            test ecx, ecx
            jz done
        again:
            push ecx
            call 0x0054aba3
            pop ecx
            dec ecx
            jnz again
        done:
            ret 0xc""", MAKER)[0])
        mu.mem_write(MAKER, rec)
        self.calls, self.steps, self.pattern = [], 0, PATTERNS["none"]
        mu.hook_add(UC_HOOK_CODE, self._maker, begin=MAKER, end=MAKER)
        mu.hook_add(UC_HOOK_CODE, self._step, begin=LOOP_NEXT, end=LOOP_NEXT)

    def u(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def _maker(self, mu, a, s, _):
        sp = mu.reg_read(UC_X86_REG_ESP)
        kind, ppos, pnrm = struct.unpack("<III", mu.mem_read(sp + 4, 12))
        pos = struct.unpack("<3f", mu.mem_read(ppos, 12))
        nrm = struct.unpack("<3f", mu.mem_read(pnrm, 12)) if pnrm else None
        seed = self.u(PTD + 0x14)
        edi, esi, ebp = (mu.reg_read(r) for r in (UC_X86_REG_EDI, UC_X86_REG_ESI, UC_X86_REG_EBP))
        cell = ((self.u(edi + 4) * 600 + self.u(edi)) * esi + self.u(sp + 0x28) + ebp) & 0xFFFFFFFF
        n = self.pattern(kind, pos, seed)
        mu.mem_write(NDRAW, struct.pack("<I", n))
        self.calls.append({"kind": kind, "pos": pos, "nrm": nrm, "seed": seed, "cell": cell, "n": n})

    def _step(self, mu, a, s, _):
        self.steps += 1

    def plant(self, place, xx, zz, kind, pattern):
        mu = self.mu
        mu.mem_write(PLACE, bytes(place))
        mu.mem_write(PTD, bytes(0x100))
        mu.mem_write(PART, bytes(0x6000))
        mu.mem_write(PART, struct.pack("<II", xx, zz))
        mu.mem_write(PART + 0x108, struct.pack("<I", zz * 20 + xx))
        self.calls, self.steps, self.pattern = [], 0, PATTERNS[pattern]
        sp = HEAP + 0x100000 - 8
        mu.mem_write(sp, struct.pack("<II", STOP, kind))
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, PART)
        for r, v in ((UC_X86_REG_EBX, 0x11111111), (UC_X86_REG_ESI, 0x22222222), (UC_X86_REG_EBP, 0x33333333)):
            mu.reg_write(r, v)
        mu.emu_start(PLANT, LOOP_END, count=200_000_000)
        end = (mu.reg_read(UC_X86_REG_ESP), mu.reg_read(UC_X86_REG_EBX), mu.reg_read(UC_X86_REG_EDI),
               mu.reg_read(UC_X86_REG_ESI), self.u(PTD + 0x14))
        return {"calls": self.calls, "steps": self.steps, "end": end}


def part_cells(place, xx, zz):
    for r in range(30):
        for c in range(30):
            yield (zz * 30 + r) * 600 + xx * 30 + c


def what(call):
    return (call["kind"], call["pos"], call["nrm"])


def main():
    stock_exe, patched_exe = image(()), image(("plantseed",))

    # ---- E (static part first: if the bytes are wrong nothing else means anything)
    print("E  the build")
    site_va, site_orig, site_new, _ = racemod.PATCHES["plantseed"][0]
    cave_va, cave_orig, cave_new, _ = racemod.PATCHES["plantseed"][1]
    base = bytearray(open(racemod.BACKUP, "rb").read())
    secs = racemod.sections(base)

    def rd(buf, va, n):
        for b, v, r, rs in racemod.sections(buf):
            if b <= va < b + v:
                return bytes(buf[r + va - b:r + va - b + n])
    check(rd(base, site_va, 10) == site_orig == bytes.fromhex("b928f36302e82a1b0200"),
          "the site 0x0042ed4c holds `mov ecx, 0x0263f328; call 0x00450880` in the factory exe")
    check(rd(patched_exe, site_va, 10) == site_new and rd(patched_exe, cave_va, len(cave_new)) == cave_new,
          f"the patched image has the jump and the {len(cave_new)}-byte cave at {cave_va:#x}")
    lo_hi = [(site_va, site_va + 10), (cave_va, cave_va + 0x80)]
    clash = [(n, hex(va)) for n, ps in racemod.PATCHES.items() if n != "plantseed" for va, o, nw, _ in ps
             if any(va < hi and va + len(nw) > lo for lo, hi in lo_hi)]
    check(not clash, f"no other extra writes the site or the cave range {cave_va:#x}..{cave_va + 0x80:#x} {clash or ''}")
    from capstone import Cs, CS_ARCH_X86, CS_MODE_32
    md = Cs(CS_ARCH_X86, CS_MODE_32)

    def norm(code, at):
        out = []
        for i in md.disasm(code, at):
            out.append(f"{i.mnemonic} {i.op_str}")
        return out
    ed_base = 0x02701000 + 0x3040
    ed = racemod.RELOCATABLE["plantseed"](ed_base)
    same = norm(ed[1][2], ed_base) == norm(cave_new, cave_va) and ed[0][0] == site_va and ed[0][1] == site_orig
    check(same, f"the World Editor's copy at {ed_base:#x} is the same instructions (calls / jumps to the same addresses)")
    print("   cave: " + " | ".join(norm(cave_new, cave_va)))

    total_parts = 0
    f_alt, f_place = files(tallcheck.FACTORY_DATA)
    for label, d in DATA:
        if not os.path.isdir(d):
            print(f"\n({label}: {d} not found, skipped)")
            continue
        alt, place = files(d)
        print(f"\n=== {label}: {d}")
        stock, patched = Planter(stock_exe, alt), Planter(patched_exe, alt)
        # the parts with the most trees and rocks, two with few, and (player's maps) the squares the player changed most:
        # the place map (trees / rocks / grass painted or taken) and the land (the volcano: GetExactAltitude above 80 m)
        score, edited_place, edited_land = [], [], []
        for zz in range(20):
            for xx in range(20):
                cells = list(part_cells(place, xx, zz))
                t = sum(1 for i in cells if 85 <= place[i] < 170)
                s = sum(1 for i in cells if place[i] >= 170)
                score.append((s * 3 + t, s, t, xx, zz))
                if t + s >= 2:
                    dp = sum(1 for i in cells if place[i] != f_place[i])
                    dl = sum(1 for i in cells if alt[4 * i:4 * i + 4] != f_alt[4 * i:4 * i + 4])
                    if dp:
                        edited_place.append((dp, s * 3 + t, s, t, xx, zz))
                    if dl:
                        edited_land.append((dl, s * 3 + t, s, t, xx, zz))
        score.sort(reverse=True)
        chosen = score[:5] + [x for x in score if x[1] >= 2 and x[2] >= 2][-2:]
        why = {(x[3], x[4]): "" for x in chosen}
        for lst, tag, k in ((edited_place, "place map", 3), (edited_land, "land", 3)):
            for x in sorted(lst, reverse=True)[:k]:
                if (x[4], x[5]) not in why:
                    chosen.append(x[1:])
                    why[(x[4], x[5])] = f", the player changed {x[0]} of its 900 cells' {tag}"
        for _, ns, nt, xx, zz in chosen:
            total_parts += 1
            print(f"-- part {xx:02}_{zz:02}: {nt} tree cells, {ns} rock cells{why[(xx, zz)]}")
            okA = okB = okC = True
            for kind in (0, 1, 2):
                for pat in ("none", "by the numbers"):
                    a = stock.plant(place, xx, zz, kind, pat)
                    b = patched.plant(place, xx, zz, kind, pat)
                    okA &= [what(c) for c in a["calls"]] == [what(c) for c in b["calls"]]
                    okA &= a["steps"] == b["steps"] == 900 and a["end"][:4] == b["end"][:4]
                    if kind == 0:
                        okB &= [c["seed"] for c in a["calls"]] == [c["seed"] for c in b["calls"]] and a["end"][4] == b["end"][4]
                    else:
                        for c in b["calls"]:
                            okC &= c["seed"] == racemod.plantseed_seed(c["cell"]) and c["cell"] == cell_at(c["pos"][0], c["pos"][2])
                        okC &= all(cell_at(c["pos"][0], c["pos"][2]) == c["cell"] for c in a["calls"])
            n_t = len(patched.plant(place, xx, zz, 1, "none")["calls"])
            n_s = len(patched.plant(place, xx, zz, 2, "none")["calls"])
            check(okA, f"A  part {xx:02}_{zz:02}: grass / {n_t} trees / {n_s} rocks asked for identically, 900 steps, same end stack")
            check(okB, f"B  part {xx:02}_{zz:02}: every grass call sees the same rand seed, same seed after the loop")
            check(okC, f"C  part {xx:02}_{zz:02}: every tree and rock starts from mix(its own cell) = the editor's cell of its place")

            # ---- D: take one, plant one
            for kind, change, label2 in ((2, "take", "a rock taken"), (1, "take", "a tree taken"), (1, "plant", "a tree planted")):
                base_s = stock.plant(place, xx, zz, kind, "by the numbers")["calls"]
                if change == "take":
                    if len(base_s) < 3:
                        continue
                    victim = base_s[len(base_s) // 3]["cell"]
                    new_place = bytearray(place)
                    new_place[victim] = 0 if kind == 2 else 42
                else:
                    empty = [i for i in part_cells(place, xx, zz) if place[i] == 0]
                    if not empty:
                        continue
                    victim = empty[len(empty) // 2]
                    new_place = bytearray(place)
                    new_place[victim] = 120
                for pat in ("two", "per object", "by the numbers"):
                    res = {}
                    for name, pl in (("stock", stock), ("patched", patched)):
                        before = {c["cell"]: (c["seed"], c["n"]) for c in pl.plant(place, xx, zz, kind, pat)["calls"]}
                        after = {c["cell"]: (c["seed"], c["n"]) for c in pl.plant(bytes(new_place), xx, zz, kind, pat)["calls"]}
                        others = [k for k in before if k != victim]
                        later = [k for k in others if k > victim]          # the loop walks the part's cells in index order
                        changed = [k for k in others if after.get(k) != before[k]]
                        same_set = set(after) - {victim} == set(others)
                        res[name] = (len(others), len(changed), len(later), victim in before, victim in after, same_set)
                    po, pc, _, p_before, p_after, p_same = res["patched"]
                    so, sc, s_later, _, _, _ = res["stock"]
                    if change == "take":
                        present_ok = p_before and not p_after
                    else:                       # a planted tree only grows where the ground passes the height / slope test
                        present_ok = not p_before
                    moved = p_before != p_after
                    contrast = sc > 0 if (moved and s_later and pat != "none") else True
                    check(pc == 0 and p_same and present_ok and contrast,
                          f"D  part {xx:02}_{zz:02}, {label2}{'' if moved else ' (its ground refuses a tree: nothing grew)'}, "
                          f"draws '{pat}': patched {pc} of {po} others changed; stock {sc} of {so} changed "
                          f"({s_later} come after it)")
        check(stock.E.msgbox == stock.E.wrapper == patched.E.msgbox == patched.E.wrapper == 0,
              f"{label}: GetExactAltitude never reached its message box (tallland in both images)")
        del stock, patched

    print(f"\n{total_parts} parts in all")

    # ---- F: the mix. The maker's first two rand() numbers pick the look: model rand() % 3, variant rand() & 3 (tree) or
    # & 1 (rock). Over every tree and rock cell of the player's map: the models come out evenly, and two neighbours share
    # their look about as often as chance says - the same as stock. srand(cell) with no mix, for contrast: the LCG's first
    # number moves only ~3.3 per seed step, so next-door cells would nearly always get the same model.
    print("\nF  the mix (the player's RE map, every generated tree and rock)")
    alt, place = files(tallcheck.RE_DATA)
    E = tallcheck.Emu(patched_exe)
    from keystone import Ks, KS_ARCH_X86, KS_MODE_32
    E.mu.mem_write(GETPTD, bytes(Ks(KS_ARCH_X86, KS_MODE_32).asm(f"mov eax, {PTD:#x}; ret", GETPTD)[0]))

    def lcg(seed):
        seed = (seed * 0x343FD + 0x269EC3) & 0xFFFFFFFF
        return seed, (seed >> 16) & 0x7FFF

    def look(seed, kind):
        seed, a = lcg(seed)
        seed, b = lcg(seed)
        return a % 3 + 1, (b & 3 if kind == 1 else b & 1) + 1

    same_rand = True
    for k in range(64):
        s = racemod.plantseed_seed(k * 7919 + 13)
        E.mu.mem_write(PTD + 0x14, struct.pack("<I", s))
        r1 = E.call(0x0054ABA3, 0, []) & 0xFFFFFFFF
        r2 = E.call(0x0054ABA3, 0, []) & 0xFFFFFFFF
        _, e1 = lcg(s)
        _, e2 = lcg(lcg(s)[0])
        same_rand &= (r1, r2) == (e1, e2)
    check(same_rand, "the game's own rand() 0x0054aba3 gives exactly this script's numbers (64 seeds, 2 draws each)")
    for kind, name, lo, hi, n_look in ((1, "trees", 85, 170, 12), (2, "rocks", 170, 256, 6)):
        cells = [i for i in range(360000) if lo <= place[i] < hi]
        models = [look(racemod.plantseed_seed(i), kind)[0] for i in cells]
        share = [models.count(m) / len(models) for m in (1, 2, 3)]
        # the map never puts two of them in touching cells: pairs of the same kind up to 4 cells (16 m) apart
        cs = set(cells)
        pairs = [(i, (r + dr) * 600 + c + dc) for i in cells for r, c in [divmod(i, 600)]
                 for dr in range(0, 5) for dc in range(-4, 5)
                 if (dr > 0 or dc > 0) and 0 <= c + dc < 600 and r + dr < 600 and (r + dr) * 600 + c + dc in cs]
        mixed = sum(look(racemod.plantseed_seed(a), kind) == look(racemod.plantseed_seed(b), kind) for a, b in pairs)
        plain = sum(look(a, kind)[0] == look(b, kind)[0] for a, b in pairs)
        chance = 1.0 / n_look
        rate = mixed / max(1, len(pairs))
        check(all(0.28 <= x <= 0.39 for x in share) and len(pairs) >= 20 and 0.4 * chance <= rate <= 1.8 * chance,
              f"{name}: {len(cells)} cells, models {share[0]:.0%} / {share[1]:.0%} / {share[2]:.0%}; {len(pairs)} close "
              f"pairs share their look {rate:.1%} (chance {chance:.1%}); without the mix the MODEL alone would match "
              f"{plain / max(1, len(pairs)):.0%}")
        # in one row the cells' numbers differ by 2 or 4 only: there the un-mixed seed draws a pattern
        row = {}
        for dc in (2, 4):
            pr = [(i, i + dc) for i in cells if i % 600 + dc < 600 and i + dc in cs]
            row[dc] = (len(pr), sum(look(a, kind)[0] == look(b, kind)[0] for a, b in pr) / max(1, len(pr)),
                       sum(look(racemod.plantseed_seed(a), kind)[0] == look(racemod.plantseed_seed(b), kind)[0]
                           for a, b in pr) / max(1, len(pr)))
        check(all(n >= 50 and 0.18 <= m <= 0.48 for n, _, m in row.values()) and row[2][1] >= 0.42 and row[4][1] <= 0.05,
              f"{name} in one row: 2 cells apart ({row[2][0]} pairs) same model {row[2][2]:.0%} with the mix, "
              f"{row[2][1]:.0%} without; 4 apart ({row[4][0]} pairs) {row[4][2]:.0%} with, {row[4][1]:.0%} without "
              f"(a stripe pattern - that is why the cell number is mixed)")
    print(f"\n{'ALL GOOD' if not FAILS else str(len(FAILS)) + ' FAILED'}")
    print(f"{sum(RAN)}/{len(RAN)} checks passed")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
