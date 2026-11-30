r"""wallstat.py - READ-ONLY: the real-walls snapshot inside the running game (audio Stage 1, 2026-11-22). crdrive.dll
keeps a status block tagged "CRWL" "IVE1" (echo.rs LIVE); this finds it in the DLL's memory and prints it a few times.

    wallstat.py [seconds, default 6]"""
import ctypes
import ctypes.wintypes as wt
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid  # noqa: E402

psapi = ctypes.WinDLL("psapi")
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE


class MODULEINFO(ctypes.Structure):
    _fields_ = [("lpBaseOfDll", ctypes.c_void_p), ("SizeOfImage", wt.DWORD), ("EntryPoint", ctypes.c_void_p)]


def module(pid, name):
    hp = k32.OpenProcess(0x0410, False, pid)
    mods = (ctypes.c_void_p * 512)()
    need = wt.DWORD()
    psapi.EnumProcessModulesEx(hp, mods, ctypes.sizeof(mods), ctypes.byref(need), 0x03)
    for m in mods[: need.value // ctypes.sizeof(ctypes.c_void_p)]:
        if not m:
            continue
        nm = ctypes.create_unicode_buffer(260)
        psapi.GetModuleBaseNameW(hp, ctypes.c_void_p(m), nm, 260)
        if nm.value.lower() == name:
            mi = MODULEINFO()
            psapi.GetModuleInformation(hp, ctypes.c_void_p(m), ctypes.byref(mi), ctypes.sizeof(mi))
            return mi.lpBaseOfDll, mi.SizeOfImage
    return None, 0


def main():
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 6.0
    pid = find_pid()
    p = Proc(pid)
    base, size = module(pid, "crdrive.dll")
    if not base:
        sys.exit("crdrive.dll is not loaded")
    tag = struct.pack("<II", 0x4C575243, 0x31455649)
    at = None
    for off in range(0, size, 0x1000):
        try:
            page = p.read(base + off, 0x1000)
        except OSError:
            continue
        k = page.find(tag)
        if k >= 0 and k % 4 == 0:
            at = base + off + k
            break
    if at is None:
        sys.exit("no status block: an older crdrive.dll (before Stage 1)")
    names = ["frames", "snapshot (1 = in use)", "buildings as MESHES", "buildings as boxes", "meshes kept",
             "mirroring faces", "workers running", "worker jobs done", "refreshes", "mesh triangles kept"]
    print(f"crdrive.dll at {base:#x}, status block at +{at - base:#x}")
    # Stage 2 (reverb bus) adds 7 more dwords; an older Stage 1 DLL has none (the bytes after its block are not its)
    stage2 = len(sys.argv) > 2 and sys.argv[2] == "--bus"
    t0 = time.time()
    while time.time() - t0 < secs:
        v = struct.unpack("<10I", p.read(at + 8, 40))
        print("  " + ", ".join(f"{n} {x}" for n, x in zip(names, v)))
        if stage2:
            b = struct.unpack("<7I", p.read(at + 48, 28))
            state = {0: "not made", 1: "PLAYING", 2: "FAILED"}.get(b[0], b[0])
            print(f"  reverb bus {state}: {b[1]} frames streamed, {b[2]} sounds fed, {b[3]} settings set, decay setting "
                  f"{b[4] / 1000:.2f} s, wet {struct.unpack('<i', struct.pack('<I', b[5]))[0] / 10:+.1f} dB, "
                  f"room closed {b[6] / 1000:.2f}")
        time.sleep(2.0)


if __name__ == "__main__":
    main()
