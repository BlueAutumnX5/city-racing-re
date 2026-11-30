r"""revk.py <strength> - LIVE TUNING (player OK 2026-11-22): the reverb bus strength in the running game. Writes ONLY
crdrive's settings +40 = 1 (set explicitly) and +44 = strength (f32, the DLL clamps 0..4), then reads them back.
Gone when the game restarts. 0x02706300 = SETTINGS (racemod DT_SETTINGS)."""
import ctypes
import ctypes.wintypes as wt
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import find_pid  # noqa: E402

SETTINGS = 0x02706300
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE


def main():
    k = float(sys.argv[1])
    pid = find_pid()
    h = k32.OpenProcess(0x0008 | 0x0010 | 0x0020, False, pid)  # VM_OPERATION | VM_READ | VM_WRITE
    if not h:
        sys.exit(f"OpenProcess failed: {ctypes.get_last_error()}")
    magic = ctypes.create_string_buffer(4)
    n = ctypes.c_size_t()
    k32.ReadProcessMemory(h, ctypes.c_void_p(SETTINGS), magic, 4, ctypes.byref(n))
    if magic.raw != b"CRDV":
        sys.exit(f"settings block not found ({magic.raw!r})")
    for off, data in ((40, struct.pack("<I", 1)), (44, struct.pack("<f", k))):
        if not k32.WriteProcessMemory(h, ctypes.c_void_p(SETTINGS + off), data, 4, ctypes.byref(n)):
            sys.exit(f"write failed: {ctypes.get_last_error()}")
    back = ctypes.create_string_buffer(8)
    k32.ReadProcessMemory(h, ctypes.c_void_p(SETTINGS + 40), back, 8, ctypes.byref(n))
    flag, val = struct.unpack("<If", back.raw)
    print(f"reverb strength now x{val:g} ({20 * __import__('math').log10(max(val, 1e-6)):+.1f} dB), flag {flag}")


if __name__ == "__main__":
    main()
