r"""enginefix.py - the player's car: read its engine damage; with --repair set it to 0 (2026-11-20, the player's money shift).

The same thing the Workshop's repair does to the engine: crdrive (lib.rs blown_engine / drive.rs limp check) sees the
game's engine damage car+0x7fd8 fall under 0.999 (blown) or under LIMP_REPAIRED 0.05 (limping after R) and puts the
engine back as new (wear 0). Only that one float of YOUR car is written; nothing else in the game is touched.

USAGE  py re-tools\enginefix.py            read only
       py re-tools\enginefix.py --repair   write 0.0 and watch it hold for 3 s"""
import ctypes
import ctypes.wintypes as wt
import struct
import sys
import time

PLAYER = 0x012D0C88          # the player's car record
C_ROLE, C_SPEED_KMH, C_ENGINE_DMG = 0xC8C, 0x7F70, 0x7FD8
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE
k32.ReadProcessMemory.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
k32.WriteProcessMemory.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]


def game_pid():
    import subprocess
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq game.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    pids = [int(l.split('","')[1]) for l in out.strip().splitlines() if l.startswith('"game.exe"')]
    if len(pids) != 1:
        sys.exit(f"need exactly one game.exe running, found {len(pids)}")
    return pids[0]


def main():
    repair = "--repair" in sys.argv
    access = 0x1000 | 0x0010 | (0x0020 | 0x0008 if repair else 0)       # QUERY_LIMITED, VM_READ (+ VM_WRITE, VM_OPERATION)
    h = k32.OpenProcess(access, False, game_pid())
    if not h:
        sys.exit(f"OpenProcess failed: {ctypes.get_last_error()}")

    def rd(a, n):
        b = ctypes.create_string_buffer(n)
        got = ctypes.c_size_t()
        if not k32.ReadProcessMemory(h, a, b, n, ctypes.byref(got)) or got.value != n:
            raise OSError(f"read {a:#x} failed")
        return b.raw

    def u32(a):
        return struct.unpack("<I", rd(a, 4))[0]

    def f32(a):
        return struct.unpack("<f", rd(a, 4))[0]

    car = u32(PLAYER)
    if not car:
        sys.exit("no player car (still in a menu?)")
    role = u32(car + C_ROLE)
    dmg = f32(car + C_ENGINE_DMG)
    state = "BLOWN (full damage)" if dmg >= 0.999 else ("limping or smoking" if dmg > 0.25 else "fine")
    print(f"your car {car:#x}: role {role} (0 = you), speed {f32(car + C_SPEED_KMH):.1f} km/h, engine damage {dmg:.3f} -> {state}")
    if role != 0:
        sys.exit("that record is not the player's car - nothing written")
    if not repair:
        return
    if not 0.0 <= dmg <= 1.0001:
        sys.exit(f"unexpected damage value {dmg} - nothing written")
    w = ctypes.c_size_t()
    if not k32.WriteProcessMemory(h, car + C_ENGINE_DMG, struct.pack("<f", 0.0), 4, ctypes.byref(w)) or w.value != 4:
        sys.exit(f"write failed: {ctypes.get_last_error()}")
    print("engine damage set to 0.000; watching 3 s (the mod would put 1.0 back if it still thought the engine blown)")
    worst = 0.0
    for _ in range(30):
        time.sleep(0.1)
        worst = max(worst, f32(car + C_ENGINE_DMG))
    print(f"highest engine damage seen afterwards: {worst:.3f} -> {'REPAIRED' if worst < 0.05 else 'NOT held - tell me'}")


if __name__ == "__main__":
    main()
