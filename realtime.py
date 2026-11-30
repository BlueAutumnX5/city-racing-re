r"""realtime.py - things the Control Panel does LIVE in the running game (the "Real-Time" tab, player 2026-11-28: "put a
new Tab 'Real-Time' ... We put things that can be do in Real-Time in this tab").

REPAIR MY CAR (player 2026-11-28, mid-race after a money shift: "maybe add repair car button"). It asks the GAME to
repair the car exactly the way its own Workshop does (factory exe, read 2026-11-28, investigations\2026-11-28-traffic):
  Workshop 0x004665d1: car state machine 0x004363d0(6) + [car+0x1ea0] = the share repaired (1.0 = all).
  State 6 = 0x0043d740 (dispatch 0x0043fa90, table 0x0043fbbc): sparks every 0.1 s, then the real repair 0x0043b570
  (the body's dents out of the vertex buffer, the 4 wheels +0x818c..+0x8198 and the engine +0x7fd8 lowered by the
  share), then back to state 1 (driving). Your steering / pedals are not touched; it takes ~1.2 s.
  The Workshop recomputes the car's performance only when you leave it; a repair on the road would keep the damaged
  engine force until the next crash. So once the game is back in state 1 with every damage at 0, this writes what the
  game's own recompute 0x004353f0 gives an undamaged car (PERF_AS_NEW, proven equal bit for bit in realtimecheck.py).
Only the player's car (role 0) is touched, and only while it is driving normally (state 1).
crdrive needs nothing: blown / limping engines come back by themselves when the damage falls (lib.rs blown_engine,
drive.rs limp_repaired).

Pure helpers (state_writes, perf_as_new) take plain values so realtimecheck.py can prove them against the game's code.
"""
import ctypes
import ctypes.wintypes as wt
import os
import struct
import time

PLAYER = 0x012D0C88                 # the player's car record
ROLE, STATE, PREV, STEP, T0, SHARE, T1, T2, T3, T4 = (0xC8C, 0x1E74, 0x1E78, 0x1E7C, 0x1E9C, 0x1EA0, 0x1EA4, 0x1EA8,
                                                      0x1EAC, 0x1EB0)
ENGINE, WHEELS = 0x7FD8, (0x818C, 0x8190, 0x8194, 0x8198)
ZONES, ZONES_N1, ZONES_N2 = 0xC98, 0xCB4, 0xCC8     # body: 0x28-byte zones, damage at +0x18 (0x004353b0)
DRIVING, REPAIRING = 1, 6
# the recompute's constants (factory .rdata; checked live before anything is written)
K = {0x568BB0: None, 0x568D84: None, 0x568548: 0.1, 0x5685A0: None, 0x5697D4: None}


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def state_writes(old_state):
    """the writes of the game's 0x004363d0(6) (car state 6 = the Workshop repair) followed by the Workshop's
    [car+0x1ea0] = 1.0, in an order that is safe while the game runs: every field first, the state itself LAST, so the
    game never sees state 6 with stale timers. [(offset, 'I' or 'f', value)]"""
    return [(PREV, "I", old_state), (STEP, "I", 0), (T0, "I", 0), (T1, "f", 0.0), (T3, "f", 0.0), (T2, "f", 0.0),
            (T4, "f", 0.0), (SHARE, "f", 1.0), (STATE, "I", REPAIRING)]


def perf_as_new(lv, base, k):
    """what the game's 0x004353f0 writes for a car with NO damage (every damage term is then exactly x 1.0): lv = the
    4 upgrade levels (+0x7fdc engine, +0x7fe0, +0x7fe4, +0x7fe8), base = {offset: float} for +0x7fa8 +0x7f7c +0x7fc4
    +0x7fbc +0x7f88, k = the .rdata constants. Single-precision, in the game's order. {offset: float}"""
    l0, l1, l2, l3 = (f32(float(x)) for x in lv)
    c_bb0, c_d84, c_01, c_5a0, c_7d4 = (k[a] for a in (0x568BB0, 0x568D84, 0x568548, 0x5685A0, 0x5697D4))
    l3b = f32(l3 * c_bb0)
    out = {
        0x7FAC: f32(l2 * c_d84),
        0x7FA4: f32(f32(f32(l2 + l3) * c_01) + base[0x7FA8]),
        0x7FC0: f32(base[0x7FC4] + l3b),
        0x7FB8: f32(base[0x7FBC] + l3b),
        0x7F78: f32(f32(l1 * c_bb0) + base[0x7F7C]),
        0x7F84: f32(f32(l0 * c_5a0) + base[0x7F88]),
    }
    out[0x7F74] = f32(out[0x7F84] * c_7d4)
    return out


# ---------------------------------------------------------------- the running game
class GameMemory:
    """our game.exe (by its full path - never the World Editor's copy or another GameTop game); write=False opens it
    read-only (the status line), write=True also for writing (the repair button)"""
    def __init__(self, exe_path, write=False):
        self.k32 = k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        k32.OpenProcess.restype = wt.HANDLE
        k32.ReadProcessMemory.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t,
                                          ctypes.POINTER(ctypes.c_size_t)]
        k32.WriteProcessMemory.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t,
                                           ctypes.POINTER(ctypes.c_size_t)]
        k32.CreateToolhelp32Snapshot.restype = wt.HANDLE
        self.h = None
        want = os.path.normcase(os.path.abspath(exe_path))
        for pid in self._pids():
            # QUERY_LIMITED + VM_READ (+ VM_WRITE + VM_OPERATION for the button)
            h = k32.OpenProcess(0x1000 | 0x0010 | (0x0020 | 0x0008 if write else 0), False, pid)
            if not h:
                continue
            buf = ctypes.create_unicode_buffer(1024)
            n = wt.DWORD(1024)
            if k32.QueryFullProcessImageNameW(wt.HANDLE(h), 0, buf, ctypes.byref(n)) and \
                    os.path.normcase(buf.value) == want:
                self.h = h
                return
            k32.CloseHandle(wt.HANDLE(h))

    def _pids(self):
        class PE32(ctypes.Structure):
            _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ProcessID", wt.DWORD),
                        ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wt.DWORD),
                        ("cntThreads", wt.DWORD), ("th32ParentProcessID", wt.DWORD),
                        ("pcPriClassBase", ctypes.c_long), ("dwFlags", wt.DWORD), ("szExeFile", wt.WCHAR * 260)]
        snap = self.k32.CreateToolhelp32Snapshot(0x2, 0)
        e = PE32()
        e.dwSize = ctypes.sizeof(e)
        out = []
        ok = self.k32.Process32FirstW(snap, ctypes.byref(e))
        while ok:
            if e.szExeFile.lower() == "game.exe":
                out.append(e.th32ProcessID)
            ok = self.k32.Process32NextW(snap, ctypes.byref(e))
        self.k32.CloseHandle(snap)
        return out

    def close(self):
        if self.h:
            self.k32.CloseHandle(wt.HANDLE(self.h))
            self.h = None

    def read(self, a, n):
        b = ctypes.create_string_buffer(n)
        got = ctypes.c_size_t()
        if not self.k32.ReadProcessMemory(self.h, a, b, n, ctypes.byref(got)) or got.value != n:
            raise OSError(f"read {a:#x} failed")
        return b.raw

    def u32(self, a):
        return struct.unpack("<I", self.read(a, 4))[0]

    def f(self, a):
        return struct.unpack("<f", self.read(a, 4))[0]

    def write(self, a, kind, v):
        data = struct.pack("<" + kind, v)
        w = ctypes.c_size_t()
        if not self.k32.WriteProcessMemory(self.h, a, data, 4, ctypes.byref(w)) or w.value != 4:
            raise OSError(f"write {a:#x} failed ({ctypes.get_last_error()})")


def damage_of(m, car):
    """(engine 0..1, [4 wheels], body 0..1 = the mean zone damage as the game's 0x004353b0 counts it)"""
    eng = m.f(car + ENGINE)
    wh = [m.f(car + o) for o in WHEELS]
    n = m.u32(car + ZONES_N1) + m.u32(car + ZONES_N2)
    body = 0.0
    if 0 < n < 4096:
        raw = m.read(m.u32(car + ZONES), 0x28 * n)
        body = sum(struct.unpack_from("<f", raw, 0x28 * i + 0x18)[0] for i in range(n)) / n
    return eng, wh, body


def percent(d):
    """the game's own damage % (0x004353b0): (body + mean of the wheels + engine) / 3"""
    eng, wh, body = d
    return 100.0 * (body + sum(wh) / 4.0 + eng) / 3.0


def repair_player(exe_path, say=print, wait=5.0):
    """the button: ask the game to repair YOUR car (Workshop way), then put its performance back to as-new.
    Returns True when repaired. `say` gets one line per step (the panel shows them)."""
    m = GameMemory(exe_path, write=True)
    if not m.h:
        say("The game is not running (or Windows refused access to it) - nothing done.")
        return False
    try:
        k = {a: m.f(a) for a in K}
        if k[0x568548] != f32(0.1):
            say("This game.exe is not the version the repair was checked on - nothing done.")
            return False
        car = m.u32(PLAYER)
        if not car:
            say("No car yet (still in a menu?) - nothing done.")
            return False
        if m.u32(car + ROLE) != 0:
            say("That record is not your car - nothing done.")
            return False
        st = m.u32(car + STATE)
        if st == REPAIRING:
            say("Your car is already being repaired.")
            return False
        if st != DRIVING:
            say(f"Your car can't be repaired right now (it is not driving normally: state {st}). Try again in a moment.")
            return False
        before = damage_of(m, car)
        for off, kind, v in state_writes(st):
            m.write(car + off, kind, v)
        t_end = time.time() + wait
        while time.time() < t_end and m.u32(car + STATE) == REPAIRING:
            time.sleep(0.05)
        if m.u32(car + STATE) == REPAIRING:
            say("The game did not finish the repair in time (paused? menu open?). It will finish when the game runs on.")
            return False
        after = damage_of(m, car)
        if max(after[0], max(after[1]), after[2]) > 1e-6:
            # something hit the car meanwhile: the game's crash code already recomputed with that damage - leave it
            say(f"Repaired, then hit again straight away: damage {percent(before):.0f}% -> {percent(after):.0f}%.")
            return True
        lv = [m.u32(car + o) for o in (0x7FDC, 0x7FE0, 0x7FE4, 0x7FE8)]
        if max(lv) > 64:
            say("Repaired; the upgrade levels look odd, so the engine power was left for the game to recompute.")
            return True
        base = {o: m.f(car + o) for o in (0x7FA8, 0x7F7C, 0x7FC4, 0x7FBC, 0x7F88)}
        for off, v in perf_as_new(lv, base, k).items():
            m.write(car + off, "f", v)
        say(f"Repaired: damage {percent(before):.0f}% -> 0% (engine {before[0]:.2f} -> 0, body {before[2]:.2f} -> 0, "
            f"wheels {max(before[1]):.2f} -> 0); full power back.")
        return True
    except OSError as e:
        say(f"Could not reach the game's memory ({e}) - stopped.")
        return False
    finally:
        m.close()


def status_line(exe_path):
    """one line for the tab: is the game running, your car's damage"""
    m = GameMemory(exe_path)
    if not m.h:
        return "Game not running."
    try:
        car = m.u32(PLAYER)
        if not car or m.u32(car + ROLE) != 0:
            return "Game running - no car yet (menu)."
        d = damage_of(m, car)
        return f"Game running - your car's damage: {percent(d):.0f}%  (engine {d[0]:.2f})"
    except OSError:
        return "Game running - could not read your car."
    finally:
        m.close()
