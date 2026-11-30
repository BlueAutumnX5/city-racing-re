r"""threadprobe.py - READ-ONLY: game.exe's threads, where each one started (module + offset) and its CPU time so far.
2026-11-22: is the echo worker (crdrive.dll worker_main) running in the game?"""
import ctypes
import ctypes.wintypes as wt
import subprocess
import sys

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
ntdll = ctypes.WinDLL("ntdll")
psapi = ctypes.WinDLL("psapi")
TH32CS_SNAPTHREAD = 0x4


class THREADENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ThreadID", wt.DWORD), ("th32OwnerProcessID", wt.DWORD),
                ("tpBasePri", wt.LONG), ("tpDeltaPri", wt.LONG), ("dwFlags", wt.DWORD)]


class MODULEINFO(ctypes.Structure):
    _fields_ = [("lpBaseOfDll", ctypes.c_void_p), ("SizeOfImage", wt.DWORD), ("EntryPoint", ctypes.c_void_p)]


k32.OpenProcess.restype = wt.HANDLE
k32.OpenThread.restype = wt.HANDLE
k32.CreateToolhelp32Snapshot.restype = wt.HANDLE


def pid():
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq game.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    p = [int(l.split('","')[1]) for l in out.strip().splitlines() if l.startswith('"game.exe"')]
    if len(p) != 1:
        sys.exit(f"{len(p)} game.exe running")
    return p[0]


def main():
    gp = pid()
    hp = k32.OpenProcess(0x0410, False, gp)  # QUERY_INFORMATION | VM_READ
    mods = (ctypes.c_void_p * 512)()
    need = wt.DWORD()
    psapi.EnumProcessModulesEx(hp, mods, ctypes.sizeof(mods), ctypes.byref(need), 0x03)
    table = []
    for m in mods[: need.value // ctypes.sizeof(ctypes.c_void_p)]:
        if not m:
            continue
        name = ctypes.create_unicode_buffer(260)
        psapi.GetModuleBaseNameW(hp, ctypes.c_void_p(m), name, 260)
        mi = MODULEINFO()
        psapi.GetModuleInformation(hp, ctypes.c_void_p(m), ctypes.byref(mi), ctypes.sizeof(mi))
        table.append((mi.lpBaseOfDll or 0, mi.SizeOfImage, name.value))

    def where(a):
        for b, s, n in table:
            if b <= a < b + s:
                return f"{n}+{a - b:#x}"
        return hex(a)

    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
    te = THREADENTRY32()
    te.dwSize = ctypes.sizeof(te)
    ok = k32.Thread32First(snap, ctypes.byref(te))
    rows = []
    while ok:
        if te.th32OwnerProcessID == gp:
            ht = k32.OpenThread(0x0040 | 0x0800, False, te.th32ThreadID)  # QUERY_INFORMATION | QUERY_LIMITED
            start = ctypes.c_void_p()
            ntdll.NtQueryInformationThread(ht, 9, ctypes.byref(start), ctypes.sizeof(start), None)
            ct, et, kt, ut = wt.FILETIME(), wt.FILETIME(), wt.FILETIME(), wt.FILETIME()
            k32.GetThreadTimes(ht, ctypes.byref(ct), ctypes.byref(et), ctypes.byref(kt), ctypes.byref(ut))
            cpu = ((kt.dwHighDateTime << 32 | kt.dwLowDateTime) + (ut.dwHighDateTime << 32 | ut.dwLowDateTime)) / 1e7
            rows.append((cpu, te.th32ThreadID, where(start.value or 0), te.tpBasePri))
            k32.CloseHandle(ht)
        ok = k32.Thread32Next(snap, ctypes.byref(te))
    rows.sort(reverse=True)
    print(f"game.exe {gp}: {len(rows)} threads (CPU seconds, id, started at, priority)")
    for cpu, tid, w, pri in rows:
        mark = "   <- crdrive.dll" if "crdrive" in w.lower() else ""
        print(f"  {cpu:9.2f} s  {tid:6d}  {w:40s} {pri}{mark}")


if __name__ == "__main__":
    main()
