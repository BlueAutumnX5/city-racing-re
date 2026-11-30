

# ---- racerchase: the police chase RACERS (and traffic) too (player 2026-11-22: "the police will chase other cars too
# that plow through peds or ramming hard to the police car. We focus on racers first ... traffic after"; then "a check
# button (Yourselves, police, traffic)"). Modal: a caught racer is OUT OF THE RACE; ALL cops in sight join; crimes as
# the player's own; panel checkboxes "Police chase: You / Racers / Traffic" = the mask (1 you, 2 racers, 4 traffic).
# crdrive.dll police.rs keeps the heat / chases (cr_police(op, a, b)); here the doors (all sites verified free,
# investigations\2026-11-22-police):
#   AI      0x0043faa1 (dispatcher, before the state is read): cr_police(2, car) - patrol cops pick up wanted cars in
#           sight (state 4), caught cars are parked out (state 1 = no brain, handbrake)
#   chase   0x0043faca `call 0x43cda0`: cr_police(3, cop) -> 0 = the player's chase (stock); 1 = ended (skip this
#           frame, already back on patrol); else the TARGET: the brain runs with the player pointer [0x012d0c88] =
#           the target and the player's wanted [0x012d044c] = its heat (PC_HEAT), then both are put back, with the
#           wrecked-cop bonus counters [0x012d0444] / [0x012d043c] / [0x012d0420] (no money for the player)
#   search  0x00441bb7 (nearest chasing car, the player's wanted drain + busted 0x0043f82d): a cop busy with a racer
#           is skipped (cr_police(4, cop) == 0)
#   ram     0x0043a851 `jne 0x43a9d6` (the collision handler's wanted rules are the player's only): a NON-player car
#           hitting a cop ([ebx+0x9d0] 0x800, role [+0xc8c] 2) harder than [0x56854c] -> cr_police(1, car, 2);
#           xmm0..7 kept (the handler keeps impact values in them)
#   peds    0x00421387 / 0x0042139c `call 0x44b670` (a car and a pedestrian touch -> die): an ALIVE pedestrian
#           ([+0x6de4] == 0) -> cr_police(1, the car, 1) first
#   you     0x0043ccbf (the patrol brain's chase start: push 4 / mov ecx,esi / call 0x4363d0): mask without 1 = the
#           police never start chasing the player
#   GO      0x00423346 `call 0x440f60` (the countdown's end: every racer -> state 3; its only caller): cr_police(5)
#           first = a new race, the last race's crimes / out cars / chases forgotten (a new racer may sit in an old
#           racer's memory)
# Settings (crdrive reads, DT_SETTINGS): +48 racers, +52 traffic, +56 never chase the player, +60 sight (police_see_m),
# +72 evade (police_evade_m).
PC_CAVE = HL_VA + 0x19200                        # .. PC_END: a free gap (freegaps.py: no patch, no named address)
PC_END = HL_VA + 0x1A000
# zero tail: state (0 / 1 / -1), fn, scratch x2, the target's heat. +0x158000 since 11-22 afternoon: at +0x154000 it
# sat INSIDE the drive log (TD_TABLE +0x153600, 256 x 32 bytes, written at runtime by smart racers / traffic), which
# overwrote the state - every door fell back to stock (player: "the police didn't respond"). tailcheck.py now
# proves no two zero-tail users overlap.
PC_STATE = HL_VA + 0x158000
assert PC_STATE >= HL_VA + 0x153600 + 256 * 32, "the police block must be past the drive log"
PC_FN = PC_STATE + 4
PC_T = PC_STATE + 8
PC_T2 = PC_STATE + 12
PC_HEAT = PC_STATE + 16                          # crdrive police.rs PC_HEAT
assert PC_HEAT + 4 <= HL_VA + HL_VSIZE
CHASE_MASK_RANGE = (0.0, 7.0)                    # 1 you, 2 racers, 4 traffic
CHASE_MASK_DEFAULT = 3.0                         # you + racers (traffic after the racers are proven)
CHASE_MASK = CHASE_MASK_DEFAULT
PLAYER_PTR = 0x012D0C88
WANTED = 0x012D044C


def _racerchase(mask):
    strs = DT_DLL_NAME.encode() + b"\0" + b"cr_police\0"
    mask = int(mask)

    def doors(s_dll):
        s_fn = s_dll + len(DT_DLL_NAME) + 1
        return f"""
        pc_load:
            cmp dword ptr [{PC_STATE:#x}], 0
            jne pc_done
            pushad
            mov dword ptr [{PC_STATE:#x}], -1
            call {DT_LOADER:#x}
            cmp dword ptr [{DT_LOADED:#x}], 1
            jne pc_out
            push {s_dll:#x}
            call dword ptr [{IAT_LOADLIBRARYA:#x}]
            test eax, eax
            jz pc_out
            push {s_fn:#x}
            push eax
            call dword ptr [{IAT_GETPROCADDRESS:#x}]
            test eax, eax
            jz pc_out
            mov dword ptr [{PC_FN:#x}], eax
            mov dword ptr [{PC_STATE:#x}], 1
        pc_out:
            popad
        pc_done:
            ret

        door_ai:
            call pc_load
            cmp dword ptr [{PC_STATE:#x}], 1
            jne ai_go
            pushad
            push 0
            push esi
            push 2
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            popad
        ai_go:
            mov eax, dword ptr [esi+0x1e74]
            jmp 0x0043faa7

        door_chase:
            call pc_load
            cmp dword ptr [{PC_STATE:#x}], 1
            jne ch_stock
            pushad
            push 0
            push ecx
            push 3
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            mov dword ptr [{PC_T:#x}], eax
            popad
            mov eax, dword ptr [{PC_T:#x}]
            test eax, eax
            jz ch_stock
            cmp eax, 1
            je ch_skip
            push dword ptr [{PLAYER_PTR:#x}]
            push dword ptr [{WANTED:#x}]
            push dword ptr [0x012d0444]
            push dword ptr [0x012d043c]
            push dword ptr [0x012d0420]
            mov dword ptr [{PLAYER_PTR:#x}], eax
            mov eax, dword ptr [{PC_HEAT:#x}]
            mov dword ptr [{WANTED:#x}], eax
            call 0x0043cda0
            pop dword ptr [0x012d0420]
            pop dword ptr [0x012d043c]
            pop dword ptr [0x012d0444]
            pop dword ptr [{WANTED:#x}]
            pop dword ptr [{PLAYER_PTR:#x}]
        ch_skip:
            ret
        ch_stock:
            jmp 0x0043cda0

        door_search:
            cmp dword ptr [{PC_STATE:#x}], 1
            jne se_orig
            pushad
            push 0
            push eax
            push 4
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            mov dword ptr [{PC_T2:#x}], eax
            popad
            cmp dword ptr [{PC_T2:#x}], 0
            je se_skip
        se_orig:
            mov ecx, dword ptr [esp+0x20]
            mov esi, eax
            jmp 0x00441bbd
        se_skip:
            jmp 0x00441bf7

        door_ram:
            cmp esi, ecx
            je ram_player
            test ebx, ebx
            jz ram_ai
            cmp dword ptr [ebx+0x9d0], 0x800
            jne ram_ai
            cmp dword ptr [ebx+0xc8c], 2
            jne ram_ai
            comiss xmm1, dword ptr [0x0056854c]
            jbe ram_ai
            cmp dword ptr [{PC_STATE:#x}], 1
            jne ram_ai
            pushad
            sub esp, 128
            movups xmmword ptr [esp], xmm0
            movups xmmword ptr [esp+16], xmm1
            movups xmmword ptr [esp+32], xmm2
            movups xmmword ptr [esp+48], xmm3
            movups xmmword ptr [esp+64], xmm4
            movups xmmword ptr [esp+80], xmm5
            movups xmmword ptr [esp+96], xmm6
            movups xmmword ptr [esp+112], xmm7
            push 2
            push esi
            push 1
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            movups xmm0, xmmword ptr [esp]
            movups xmm1, xmmword ptr [esp+16]
            movups xmm2, xmmword ptr [esp+32]
            movups xmm3, xmmword ptr [esp+48]
            movups xmm4, xmmword ptr [esp+64]
            movups xmm5, xmmword ptr [esp+80]
            movups xmm6, xmmword ptr [esp+96]
            movups xmm7, xmmword ptr [esp+112]
            add esp, 128
            popad
        ram_ai:
            jmp 0x0043a9d6
        ram_player:
            jmp 0x0043a857

        door_ped_a:
            cmp dword ptr [ecx+0x6de4], 0
            jne pa_go
            cmp dword ptr [{PC_STATE:#x}], 1
            jne pa_go
            pushad
            push 1
            push edi
            push 1
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            popad
        pa_go:
            jmp 0x0044b670

        door_ped_b:
            cmp dword ptr [ecx+0x6de4], 0
            jne pb_go
            cmp dword ptr [{PC_STATE:#x}], 1
            jne pb_go
            pushad
            push 1
            push esi
            push 1
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            popad
        pb_go:
            jmp 0x0044b670

        door_you:
            cmp dword ptr [{DT_SETTINGS + 56:#x}], 1
            je you_no
            push 4
            mov ecx, esi
            call 0x004363d0
            jmp 0x0043ccc8
        you_no:
            jmp 0x0043cd3a

        door_go:
            cmp dword ptr [{PC_STATE:#x}], 1
            jne go_go
            pushad
            push 0
            push 0
            push 5
            call dword ptr [{PC_FN:#x}]
            add esp, 12
            popad
        go_go:
            jmp 0x00440f60
        """

    # assemble once to learn the size and the doors' offsets (labels), then again with the strings placed after it
    import keystone
    ks = keystone.Ks(keystone.KS_ARCH_X86, keystone.KS_MODE_32)

    def offsets(src, at):
        # each door's address: assemble the text up to its label
        out = {}
        for lab in ("door_ai", "door_chase", "door_search", "door_ram", "door_ped_a", "door_ped_b", "door_you", "door_go"):
            head = src.split(lab + ":")[0]
            enc, _ = ks.asm(head, at)
            out[lab] = at + len(enc or [])
        return out

    code = _s2asm(doors(PC_CAVE + 0x800), PC_CAVE, PC_END)
    s_dll = PC_CAVE + ((len(code) + 3) & ~3)
    src = doors(s_dll)
    code = _s2asm(src, PC_CAVE, PC_END)
    assert s_dll + len(strs) <= PC_END, f"racerchase doors + names: {s_dll + len(strs) - PC_CAVE} bytes"
    at = offsets(src, PC_CAVE)
    blob = code + bytes(s_dll - PC_CAVE - len(code)) + strs

    def call_to(site, target):
        return b"\xe8" + struct.pack("<i", target - (site + 5))

    sight = float(POLICE_SEE)
    evade = float(EVADE)
    return [
        (PC_CAVE, bytes(len(blob)), blob, f"police chase racers: the doors ({len(code)} bytes) + crdrive.dll / cr_police"),
        (0x0043FAA1, bytes.fromhex("8b86741e0000"), _s2jmp(0x0043FAA1, at["door_ai"], 6),
         "police chase racers: every AI car asks crdrive first (patrol cops pick up wanted cars, caught ones stay out)"),
        (0x0043FACA, bytes.fromhex("e8d1d2ffff"), call_to(0x0043FACA, at["door_chase"]),
         "police chase racers: the chase brain chases a racer as if it were the player (put back after)"),
        (0x00441BB7, bytes.fromhex("8b4c24208bf0"), _s2jmp(0x00441BB7, at["door_search"], 6),
         "police chase racers: a cop busy with a racer never busts / holds the player's wanted"),
        (0x0043A851, bytes.fromhex("0f857f010000"), _s2jmp(0x0043A851, at["door_ram"], 6),
         "police chase racers: a racer ramming a cop hard is blamed"),
        (0x00421387, bytes.fromhex("e8e4a20200"), call_to(0x00421387, at["door_ped_a"]),
         "police chase racers: the car that kills a pedestrian is blamed (1)"),
        (0x0042139C, bytes.fromhex("e8cfa20200"), call_to(0x0042139C, at["door_ped_b"]),
         "police chase racers: the car that kills a pedestrian is blamed (2)"),
        (0x0043CCBF, bytes.fromhex("6a048bcee80897ffff"), _s2jmp(0x0043CCBF, at["door_you"], 9),
         "police chase: the 'You' box (off = the police never start chasing the player)"),
        (0x00423346, bytes.fromhex("e815dc0100"), call_to(0x00423346, at["door_go"]),
         "police chase racers: a race's GO forgets the last race's crimes"),
        (DT_SETTINGS + 48, bytes(4), struct.pack("<I", 1 if mask & 2 else 0), "police chase: racers"),
        (DT_SETTINGS + 52, bytes(4), struct.pack("<I", 1 if mask & 4 else 0), "police chase: traffic"),
        (DT_SETTINGS + 56, bytes(4), struct.pack("<I", 0 if mask & 1 else 1), "police chase: never the player"),
        (DT_SETTINGS + 60, bytes(4), struct.pack("<f", sight), f"police chase: sight {sight:g} m (policeeyes)"),
        (DT_SETTINGS + 72, bytes(4), struct.pack("<f", evade), f"police chase: evade {evade:g} m (evade)"),
    ]


def set_chase_mask(m):
    """(Re)build PATCHES['racerchase'] for a mask: 1 you, 2 racers, 4 traffic."""
    global CHASE_MASK
    v = float(m)
    if v != int(v) or not 0 <= v <= 7:
        raise ValueError(f"police chase mask {m}: 0..7 (1 you, 2 racers, 4 traffic)")
    CHASE_MASK = v
    PATCHES["racerchase"] = _racerchase(int(v))


set_chase_mask(_saved("chase_mask", CHASE_MASK_DEFAULT))
