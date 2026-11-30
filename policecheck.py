"""policecheck.py - racemod `racerchase` (the police chase RACERS too, 2026-11-22) on the REAL exe and the REAL
crdrive.dll in Unicorn (drivesim2.DCar: the patched exe, the DLL mapped, its loader stubbed). A racer, cops at 50 / 70
/ 150 m, the player, a pedestrian in the game's car list; the doors run as the game would reach them:
  1 a pedestrian killed by the racer (door 0x00421387) -> blamed, then the game's die() as before
  2 the AI door 0x0043faa1: the cops in sight (50, 70 m) start chasing it, the far one (150 m) does not
  3 the chase door 0x0043faca: the brain runs with the player pointer = the racer and the wanted = its heat; both put
    back after, with the bonus counters (no money for the player); a cop chasing the PLAYER: untouched
  4 the player's busted search 0x00441b70: cops busy with the racer are skipped, a player's chaser is found
  5 a racer ramming a cop (door 0x0043a851): blamed, xmm0..7 kept; the player's own car takes the stock path
  6 caught (a cop 5 m away, the racer at 4 km/h for 5 s): out of the race (state 1, handbrake), cops on patrol
  7 the 'You' box off: the patrol brain's chase start (0x0043ccbf) skips the player; on: the stock start
  8 GHOST cops (2026-11-26): a cop stuck / wrecked when its racer's chase ends remembers no chase - the game's
    lightbar / busted search 0x00441b70 finds nobody, the game's unstick 0x004386c0 sends it on patrol; 'You' off: no
    cop ever counts as the player's, a stray state-4 cop patrols instead of chasing, racers are still chased
    policecheck.py      exit 0 = all passed"""
import struct
import sys

import racemod
import drivesim2 as ds2
from drivesim import build, check, OK
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_ESI,
                               UC_X86_REG_ESP, UC_X86_REG_EIP, UC_X86_REG_XMM0)

MGR, PLAYER_PTR, WANTED = 0x02649368, 0x012D0C88, 0x012D044C
BONUS = (0x012D0444, 0x012D043C, 0x012D0420)
CARS = 0x08000000
RACER, COP1, COP2, COP3, PED = (CARS + k * 0x10000 for k in range(5))


def world(c):
    mu = c.mu
    mu.mem_map(CARS, 0x60000, UC_PROT_ALL)
    player = c.CAR
    c.w32(player + 0xc8c, 0)
    for car, role, state, x in ((RACER, 1, 3, 0.0), (COP1, 2, 2, 50.0), (COP2, 2, 2, -70.0), (COP3, 2, 2, 150.0)):
        c.w32(car + 0xc8c, role)
        c.w32(car + 0x1e74, state)
        c.w32(car + 0x9d0, 0x800)
        for k, v in enumerate((x, 0.0, 0.0)):
            c.wf(car + 0xa18 + 4 * k, v)
        c.wf(car + 0x7f70, 80.0)
    c.w32(PED + 0x9d0, 0x2000)
    c.w32(PED + 0x6de4, 0)
    lst = [player, RACER, COP1, COP2, COP3]
    for k, car in enumerate(lst):
        c.w32(MGR + 0x28 + 4 * k, car)
    c.w32(MGR + 0x128, len(lst))
    c.w32(PLAYER_PTR, player)
    c.wf(WANTED, 0.0)
    return player


def run(c, start, until, regs=None, stack=(), count=2_000_000):
    """from `start` to `until` with these registers and these dwords on the stack (top first)"""
    mu = c.mu
    esp = c.STACK + 0x8000 - 4 * len(stack)
    for k, v in enumerate(stack):
        c.w32(esp + 4 * k, v)
    mu.reg_write(UC_X86_REG_ESP, esp)
    for r, v in (regs or {}).items():
        mu.reg_write(r, v)
    mu.emu_start(start, until, count=count)
    return mu.reg_read(UC_X86_REG_EIP) == until


def ai(c, car):
    """the dispatcher's door for one car (to where it reads the state)"""
    return run(c, 0x0043FAA1, 0x0043FAA7, {UC_X86_REG_ESI: car})


def main():
    racemod.set_chase_mask(3)                      # you + racers
    exe = build(["racerchase"])
    c = ds2.DCar(exe, "01")
    player = world(c)
    print("racerchase: mask 3 (you + racers); settings +48..+72:",
          [c.u32(racemod.DT_SETTINGS + o) for o in (48, 52, 56)], c.f32(racemod.DT_SETTINGS + 60),
          c.f32(racemod.DT_SETTINGS + 72))

    # 0 one AI frame first (the game runs it every frame from the start): the AI door loads crdrive.dll; the
    #   pedestrian doors are on the hot contact path and never load it themselves
    for car in (player, RACER, COP1, COP2, COP3):
        assert ai(c, car), f"AI door {car:#x}"
    check(f"crdrive.dll loaded by the AI door ({c.loads}), nobody chasing yet",
          racemod.DT_DLL_NAME in c.loads and [c.u32(x + 0x1e74) for x in (COP1, COP2, COP3)] == [2, 2, 2])
    # the drive log (smart racers / traffic write it every frame in the real game) full of junk from here on: the
    # 11-22 live bug - the police state block sat inside it, so the doors went back to stock
    c.mu.mem_write(racemod.TD_TABLE, b"\x38\x2e\xfd\x32" * (racemod.TD_SLOTS * racemod.TD_ENTRY // 4))
    for car in (player, RACER, COP1, COP2, COP3):
        ai(c, car)
    check("the drive log full of junk: the police state block untouched (state 1 = loaded)",
          c.u32(racemod.PC_STATE) == 1 and c.u32(racemod.PC_FN) != 0x32FD2E38)

    # 1 the racer kills a pedestrian: door A (esi = the pedestrian, edi = the car) at the call of die()
    got = run(c, 0x00421387, 0x0044B670, {UC_X86_REG_ECX: PED, UC_X86_REG_ESI: PED, UC_X86_REG_EDI: RACER},
              stack=(1,))
    esp = c.mu.reg_read(UC_X86_REG_ESP)
    check("a pedestrian killed by the racer: the door runs, then the game's die() as before (the pedestrian in ecx, "
          "its 1 on the stack, the return to 0x42138c)",
          got and c.mu.reg_read(UC_X86_REG_ECX) == PED and c.u32(esp) == 0x0042138C and c.u32(esp + 4) == 1)
    c.w32(PED + 0x6de4, 1)                         # a dead pedestrian hit again: no second blame
    run(c, 0x00421387, 0x0044B670, {UC_X86_REG_ECX: PED, UC_X86_REG_ESI: PED, UC_X86_REG_EDI: RACER}, stack=(1,))
    c.w32(PED + 0x6de4, 0)

    # 2 one AI frame for every car: the cops in sight start chasing it
    for car in (player, RACER, COP1, COP2, COP3):
        assert ai(c, car), f"AI door {car:#x}"
    states = [c.u32(x + 0x1e74) for x in (COP1, COP2, COP3)]
    check(f"the cops at 50 / 70 m chase the racer (state 4), the one at 150 m (past the {c.f32(racemod.DT_SETTINGS + 60):g} m "
          f"sight) stays on patrol: {states}", states == [4, 4, 2])

    # 3 the chase brain for COP1: hooked at its entry - what it sees, then it "returns"
    seen = {}
    def brain(uc, addr, size, _):
        seen["player"] = struct.unpack("<I", uc.mem_read(PLAYER_PTR, 4))[0]
        seen["wanted"] = struct.unpack("<f", uc.mem_read(WANTED, 4))[0]
        seen["ecx"] = uc.reg_read(UC_X86_REG_ECX)
        for a in BONUS:                            # the brain "pays" the player for a wreck
            uc.mem_write(a, struct.pack("<I", 777))
        sp = uc.reg_read(UC_X86_REG_ESP)
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(sp, 4))[0])
        uc.reg_write(UC_X86_REG_ESP, sp + 4)
    h = c.mu.hook_add(UC_HOOK_CODE, brain, begin=0x0043CDA0, end=0x0043CDA0)
    for a in BONUS:
        c.w32(a, 5)
    c.wf(WANTED, 0.12)
    got = run(c, 0x0043FACA, 0x0043FACF, {UC_X86_REG_ECX: COP1, UC_X86_REG_ESI: COP1})
    check(f"the chase brain for a cop on the racer: it sees the player pointer = the racer ({seen.get('player', 0):#x}), "
          f"the wanted = its heat ({seen.get('wanted', 0):.2f}), ecx = the cop",
          got and seen.get("player") == RACER and abs(seen.get("wanted", 0) - 0.4) < 0.002 and seen.get("ecx") == COP1)
    check(f"after it: the player pointer, the player's wanted (0.12) and the bonus counters (5) are back: "
          f"{c.u32(PLAYER_PTR):#x}, {c.f32(WANTED):.2f}, {[c.u32(a) for a in BONUS]}",
          c.u32(PLAYER_PTR) == player and abs(c.f32(WANTED) - 0.12) < 1e-6 and all(c.u32(a) == 5 for a in BONUS))
    c.w32(COP3 + 0x1e74, 4)                       # a cop chasing the PLAYER (the stock chase)
    seen.clear()
    got = run(c, 0x0043FACA, 0x0043FACF, {UC_X86_REG_ECX: COP3, UC_X86_REG_ESI: COP3})
    check(f"a cop chasing the player: the brain sees the player ({seen.get('player', 0):#x}), wanted as it was",
          got and seen.get("player") == player and abs(seen.get("wanted", 0) - 0.12) < 1e-6)
    for a in BONUS:
        c.w32(a, 0)
    c.mu.hook_del(h)

    # 4 the player's busted search 0x00441b70(position, max distance), thiscall on the car manager
    pos = c.STACK + 0xA000
    for k, v in enumerate((0.0, 0.0, 0.0)):
        c.wf(pos + 4 * k, v)
    got = run(c, 0x00441B70, c.RET, {UC_X86_REG_ECX: MGR}, stack=(c.RET, pos, struct.unpack("<I", struct.pack("<f", 1000.0))[0]))
    found = c.mu.reg_read(UC_X86_REG_EAX)
    check(f"the player's busted / wanted-drain search: the cops on the racer (50 / 70 m) are skipped, the player's "
          f"chaser (150 m) is the one found: {found:#x}", got and found == COP3)
    c.w32(COP3 + 0x1e74, 2)
    c.w32(COP3 + 0x1e78, 2)

    # 5 the racer rams COP1 hard: blamed, xmm kept; the player's car: the stock path
    marks = [struct.pack("<4f", k + 0.25, k + 0.5, k + 0.75, k + 1.0) for k in range(8)]
    for k in range(8):
        c.mu.reg_write(UC_X86_REG_XMM0 + k, int.from_bytes(marks[k], "little"))
    c.mu.reg_write(UC_X86_REG_XMM0 + 1, int.from_bytes(struct.pack("<4f", 0.9, 0, 0, 0), "little"))
    regs = {UC_X86_REG_ESI: RACER, UC_X86_REG_ECX: player, UC_X86_REG_EBX: COP1, UC_X86_REG_EDI: 0,
            UC_X86_REG_EAX: 2}
    got = run(c, 0x0043A851, 0x0043A9D6, regs)
    kept = all(c.mu.reg_read(UC_X86_REG_XMM0 + k) == int.from_bytes(marks[k], "little") for k in (0, 2, 3, 4, 5, 6, 7))
    kept = kept and c.mu.reg_read(UC_X86_REG_XMM0 + 1) == int.from_bytes(struct.pack("<4f", 0.9, 0, 0, 0), "little")
    check("a racer ramming a cop hard: on to the AI path (0x43a9d6), xmm0..7 exactly as they were", got and kept)
    regs[UC_X86_REG_ESI] = player
    got = run(c, 0x0043A851, 0x0043A857, regs)
    check("the player's car: the stock wanted rules (0x43a857)", got)

    # 6 caught: COP1 5 m behind, the racer at 4 km/h; AI frames until it is out
    c.wf(COP1 + 0xa18, 5.0)
    c.wf(RACER + 0x7f70, 4.0)
    dt = c.f32(0x012D04A8)
    t = 0.0
    while c.u32(RACER + 0x1e74) != 1 and t < 10.0:
        for car in (RACER, COP1, COP2):
            ai(c, car)
        t += dt
    out = (c.u32(RACER + 0x1e74), c.u32(RACER + 0x7f98), c.u32(COP1 + 0x1e74), c.u32(COP2 + 0x1e74),
           c.u32(COP1 + 0x1e78))
    check(f"caught after {t:.2f} s (5 s): the racer OUT (state {out[0]}, handbrake {out[1]}), the cops back on patrol "
          f"({out[2]}, {out[3]}; was-chasing cleared: {out[4]})",
          abs(t - 5.0) < 0.1 and out == (1, 1, 2, 2, 2))
    c.w32(RACER + 0x1e74, 3)                     # the race sets it racing again
    ai(c, RACER)
    check("it stays out (the next frame puts it back to state 1)", c.u32(RACER + 0x1e74) == 1)

    # 6b the next race's GO (0x00423346 call 0x440f60, the countdown's end): the door forgets the last race, then
    #    the game's own loop sets every racer going (state 3, handbrake off 0x440f93); nothing parks it after
    c.wf(RACER + 0x7f70, 0.0)
    # to the end of the racer loop 0x440faa (after it the GO sets up the player's car - not modelled here); the
    # return address 0x42334b still on the stack = the door went through as a plain call
    got = run(c, 0x00423346, 0x00440FAA, {UC_X86_REG_ECX: MGR})
    got = got and c.u32(c.mu.reg_read(UC_X86_REG_ESP) + 16) == 0x0042334B   # under the loop's 4 pushes
    go = (c.u32(RACER + 0x1e74), c.u32(RACER + 0x7f98))
    for _ in range(3):
        for car in (RACER, COP1, COP2):
            ai(c, car)
    after = (c.u32(RACER + 0x1e74), c.u32(RACER + 0x7f98), c.u32(COP1 + 0x1e74), c.u32(COP2 + 0x1e74))
    check(f"the next race's GO: the game sets the racer going (state {go[0]}, handbrake {go[1]}); 3 AI frames later "
          f"it is still racing (state {after[0]}, handbrake {after[1]}), no cop on it ({after[2]}, {after[3]})",
          got and go == (3, 0) and after == (3, 0, 2, 2))
    # and caught again in this race -> out again (the new race starts clean, not immune)
    got = run(c, 0x00421387, 0x0044B670, {UC_X86_REG_ECX: PED, UC_X86_REG_ESI: PED, UC_X86_REG_EDI: RACER},
              stack=(1,))
    for car in (RACER, COP1, COP2):
        ai(c, car)
    check(f"a pedestrian in the new race: chased again ({c.u32(COP1 + 0x1e74)}, {c.u32(COP2 + 0x1e74)})",
          got and (c.u32(COP1 + 0x1e74), c.u32(COP2 + 0x1e74)) == (4, 4))
    c.wf(RACER + 0x7f70, 4.0)
    t = 0.0
    while c.u32(RACER + 0x1e74) != 1 and t < 10.0:
        for car in (RACER, COP1, COP2):
            ai(c, car)
        t += dt
    check(f"and caught again after {t:.2f} s: out (state {c.u32(RACER + 0x1e74)})",
          abs(t - 5.0) < 0.1 and c.u32(RACER + 0x1e74) == 1)

    # 7 the 'You' box: the patrol brain's chase start
    c.w32(COP3 + 0x1e74, 2)
    got = run(c, 0x0043CCBF, 0x0043CCC8, {UC_X86_REG_ESI: COP3})
    check("'You' on: the stock chase start (setter -> state 4)", got and c.u32(COP3 + 0x1e74) == 4)
    racemod.set_chase_mask(2)                      # racers only
    c2 = ds2.DCar(build(["racerchase"]), "01")
    world(c2)
    got = run(c2, 0x0043CCBF, 0x0043CD3A, {UC_X86_REG_ESI: COP3})
    check("'You' off: the patrol brain skips the chase start (0x43cd3a), the cop stays on patrol",
          got and c2.u32(COP3 + 0x1e74) == 2)
    # 8 GHOST cops (live 2026-11-26: "the lightbar lights when I crash into a car, the police chase racers"; "they
    #   switched to me ... when I stop they stop but do not arrest me"). The game's search 0x00441b70 (lightbar = the
    #   player's wanted > 0 + one found within 60 m; busted) counts a car whose state OR remembered state [+0x1e78] is
    #   4. The chase brain keeps 4 remembered when a cop gets STUCK (state 5, 0x0043d563) or WRECKED (traffic,
    #   0x0043d69d); the police unstick 0x004386c0 goes back to it.
    def search():
        ok = run(c, 0x00441B70, c.RET, {UC_X86_REG_ECX: MGR},
                 stack=(c.RET, pos, struct.unpack("<I", struct.pack("<f", 1000.0))[0]))
        return ok, c.mu.reg_read(UC_X86_REG_EAX)

    c.w32(COP3 + 0x1e74, 2)
    c.w32(COP3 + 0x1e78, 2)
    run(c, 0x00423346, 0x00440FAA, {UC_X86_REG_ECX: MGR})          # a new race: the out racer races again
    run(c, 0x00421387, 0x0044B670, {UC_X86_REG_ECX: PED, UC_X86_REG_ESI: PED, UC_X86_REG_EDI: RACER}, stack=(1,))
    c.wf(RACER + 0x7f70, 80.0)
    for car in (RACER, COP1, COP2):
        ai(c, car)
    chasing = (c.u32(COP1 + 0x1e74), c.u32(COP2 + 0x1e74))
    c.w32(COP1 + 0x1e78, 4)                       # COP1 stuck: the brain's direct write (4 remembered, state 5)
    c.w32(COP1 + 0x1e74, 5)
    c.w32(COP2 + 0xc8c, 3)                        # COP2 wrecked: now traffic, 4 remembered, a new state
    c.w32(COP2 + 0x1e78, 4)
    c.w32(COP2 + 0x1e74, 0)
    for car in (RACER, COP1, COP2):
        ai(c, car)
    c.w32(RACER + 0x1e74, 1)                      # the racer finishes: its chase ends while COP1 is stuck
    for car in (RACER, COP1, COP2):
        ai(c, car)
    mem = (c.u32(COP1 + 0x1e74), c.u32(COP1 + 0x1e78), c.u32(COP2 + 0x1e78))
    check(f"a stuck cop (state 5) and a wrecked one when the racer's chase ends: neither remembers a chase "
          f"(chasing {chasing}; COP1 state {mem[0]} remembers {mem[1]}, the wreck remembers {mem[2]})",
          chasing == (4, 4) and mem[0] == 5 and mem[1] == 2 and mem[2] != 4)
    got, found = search()
    check(f"the game's lightbar / busted search near the player finds no chaser (BEFORE: a ghost): {found:#x}",
          got and found == 0)
    c.wf(COP1 + 0x1eb0, 1000.0)                   # the unstick's timer run out
    got = run(c, 0x004386C0, c.RET, {UC_X86_REG_ECX: COP1}, stack=(c.RET,))
    check(f"the game's police unstick 0x4386c0 sends it back on PATROL (BEFORE: chase = the stock brain on the "
          f"player): state {c.u32(COP1 + 0x1e74)}", got and c.u32(COP1 + 0x1e74) == 2)

    # 8b 'You' off (mask 2, the player's choice 11-26): no cop is ever the player's
    seen.clear()
    h = c2.mu.hook_add(UC_HOOK_CODE, brain, begin=0x0043CDA0, end=0x0043CDA0)
    p2 = c2.u32(PLAYER_PTR)
    for car in (p2, RACER, COP1, COP2, COP3):
        ai(c2, car)
    c2.w32(COP3 + 0x1e74, 2)
    run(c2, 0x004363D0, c2.RET, {UC_X86_REG_ECX: COP3}, stack=(c2.RET, 4))   # anything starts a chase (the setter)
    for k, v in enumerate((0.0, 0.0, 0.0)):
        c2.wf(pos + 4 * k, v)
    ok1 = run(c2, 0x00441B70, c2.RET, {UC_X86_REG_ECX: MGR},
              stack=(c2.RET, pos, struct.unpack("<I", struct.pack("<f", 1000.0))[0]))
    found = c2.mu.reg_read(UC_X86_REG_EAX)
    check(f"'You' off: a cop in state 4 does not count for the lightbar / busted search: {found:#x}",
          ok1 and found == 0)
    got = run(c2, 0x0043FACA, 0x0043FACF, {UC_X86_REG_ECX: COP3, UC_X86_REG_ESI: COP3})
    check(f"'You' off: its chase brain does not run, it goes on patrol (state {c2.u32(COP3 + 0x1e74)}, "
          f"remembers {c2.u32(COP3 + 0x1e78)})",
          got and "player" not in seen and (c2.u32(COP3 + 0x1e74), c2.u32(COP3 + 0x1e78)) == (2, 2))
    run(c2, 0x00421387, 0x0044B670, {UC_X86_REG_ECX: PED, UC_X86_REG_ESI: PED, UC_X86_REG_EDI: RACER}, stack=(1,))
    for car in (RACER, COP1, COP2):
        ai(c2, car)
    got = run(c2, 0x0043FACA, 0x0043FACF, {UC_X86_REG_ECX: COP1, UC_X86_REG_ESI: COP1})
    check(f"'You' off: racers are still chased (COP1 state {c2.u32(COP1 + 0x1e74)}, its brain sees "
          f"{seen.get('player', 0):#x} = the racer)",
          got and c2.u32(COP1 + 0x1e74) == 4 and seen.get("player") == RACER)
    c2.mu.hook_del(h)

    racemod.set_chase_mask(racemod._saved("chase_mask", racemod.CHASE_MASK_DEFAULT))

    print(f"{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
