r"""LIVE test of the 2026-11-12 World Editor build on a SCRATCH COPY (D:\Projects Overflow\City Racing EditorTest).
The player's Editor copy is only read (copied). Checks: start, terrain under a shipped road + undo, gizmo number fields
(X, heading, pitch, roll, size -> a scaled copy), the gravity-gun twist, a chained long bridge, save, restart, reload."""
import ctypes, ctypes.wintypes as wt, math, os, shutil, struct, subprocess, sys, time
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpak

SRC = r"D:\Projects Overflow\City Racing Editor"
DST = r"D:\Projects Overflow\City Racing EditorTest"
OUT = os.path.dirname(os.path.abspath(__file__))
K, U = ctypes.windll.kernel32, ctypes.windll.user32
PS = ctypes.windll.psapi
K.OpenProcess.restype = wt.HANDLE
MAP = 0x012D0CE0
HEIGHTS = MAP + 0x215C
CAMERA = 0x02610010
V = 0x02701000 + 0x800
F = V + 0x80
fl = "ACC ACCB VMAX VMAXB MAXNOW AMAX TRATE SENS SX SY YAW PITCH".split()
YAW, PITCH = F + 4 * fl.index("YAW"), F + 4 * fl.index("PITCH")
OK = []


def check(label, good):
    OK.append(bool(good))
    print(f"  {'OK ' if good else 'BAD'} {label}", flush=True)


def export_rva(dll, name):
    b = open(dll, "rb").read()
    pe = struct.unpack_from("<I", b, 0x3C)[0]
    opt = pe + 24
    exp_rva = struct.unpack_from("<I", b, opt + 96)[0]
    nsec = struct.unpack_from("<H", b, pe + 6)[0]
    sec0 = opt + struct.unpack_from("<H", b, pe + 20)[0]

    def off(rva):
        for s in range(nsec):
            o = sec0 + 40 * s
            va, vs, raw = struct.unpack_from("<I", b, o + 12)[0], struct.unpack_from("<I", b, o + 8)[0], struct.unpack_from("<I", b, o + 20)[0]
            if va <= rva < va + max(vs, 1):
                return raw + rva - va
    e = off(exp_rva)
    n_names, f_rva, n_rva, o_rva = struct.unpack_from("<IIII", b, e + 24)
    for i in range(n_names):
        nm = b[off(struct.unpack_from("<I", b, off(n_rva) + 4 * i)[0]):].split(b"\0")[0].decode()
        if nm == name:
            ordn = struct.unpack_from("<H", b, off(o_rva) + 2 * i)[0]
            return struct.unpack_from("<I", b, off(f_rva) + 4 * ordn)[0]


class Game:
    def __init__(self):
        self.p = subprocess.Popen([os.path.join(DST, "game.exe")], cwd=DST)
        self.h = None
        for _ in range(120):
            time.sleep(0.5)
            self.h = self.window()
            if self.h:
                break
        self.hp = K.OpenProcess(0x1F0FFF, False, self.p.pid)

    def window(self):
        found = []
        cb = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)

        def f(h, l):
            q = wt.DWORD()
            U.GetWindowThreadProcessId(h, ctypes.byref(q))
            if q.value == self.p.pid and U.IsWindowVisible(h):
                found.append(h)
            return True
        U.EnumWindows(cb(f), 0)
        return found[0] if found else None

    def module(self, name):
        mods = (wt.HMODULE * 512)()
        need = wt.DWORD()
        PS.EnumProcessModulesEx(self.hp, mods, ctypes.sizeof(mods), ctypes.byref(need), 3)
        for m in mods[:need.value // ctypes.sizeof(wt.HMODULE)]:
            buf = ctypes.create_unicode_buffer(260)
            PS.GetModuleFileNameExW(self.hp, wt.HMODULE(m), buf, 260)
            if buf.value.lower().endswith(name):
                return m

    def rd(self, a, n):
        b = ctypes.create_string_buffer(n)
        got = ctypes.c_size_t()
        K.ReadProcessMemory(self.hp, ctypes.c_void_p(a), b, n, ctypes.byref(got))
        return b.raw[:got.value]

    def wr(self, a, data):
        got = ctypes.c_size_t()
        K.WriteProcessMemory(self.hp, ctypes.c_void_p(a), data, len(data), ctypes.byref(got))

    def u(self, a):
        return struct.unpack("<I", self.rd(a, 4))[0]

    def front(self):
        for _ in range(120):
            if U.GetForegroundWindow() == self.h:
                return True
            U.keybd_event(0x12, 0, 0, 0)
            U.keybd_event(0x12, 0, 2, 0)
            U.SetForegroundWindow(self.h)
            time.sleep(0.5)
        return False

    def client(self):
        r = wt.RECT()
        U.GetClientRect(self.h, ctypes.byref(r))
        p = wt.POINT(0, 0)
        U.ClientToScreen(self.h, ctypes.byref(p))
        return p.x, p.y, r.right, r.bottom

    def shot(self, name):
        try:
            from PIL import ImageGrab
            cx, cy, w, h = self.client()
            if U.GetForegroundWindow() == self.h:
                ImageGrab.grab((cx, cy, cx + w, cy + h)).save(os.path.join(OUT, name))
        except Exception as e:
            print("   (no picture:", e, ")")

    def tap(self, vk, mod=None):
        if mod:
            U.keybd_event(mod, 0, 0, 0)
            time.sleep(0.08)
        U.keybd_event(vk, 0, 0, 0)
        time.sleep(0.05)
        U.keybd_event(vk, 0, 2, 0)
        if mod:
            time.sleep(0.05)
            U.keybd_event(mod, 0, 2, 0)
        time.sleep(0.35)

    def type(self, s):
        for c in s:
            self.tap({"-": 0xBD, ".": 0xBE}.get(c, ord(c)))

    def move(self, x, y):
        cx, cy, w, h = self.client()
        U.SetCursorPos(cx + x, cy + y)
        time.sleep(0.2)
        U.SetCursorPos(cx + x + 1, cy + y)
        time.sleep(0.15)
        U.SetCursorPos(cx + x, cy + y)
        time.sleep(0.3)

    def click(self, x, y, hold=0.08):
        self.move(x, y)
        U.mouse_event(2, 0, 0, 0, 0)
        time.sleep(hold)
        U.mouse_event(4, 0, 0, 0, 0)
        time.sleep(0.5)

    def buttons(self):
        base = self.module("crworld.dll")
        a = base + export_rva(os.path.join(DST, "crworld.dll"), "CW_UI")
        n = int(struct.unpack("<f", self.rd(a, 4))[0])
        v = struct.unpack(f"<{n * 5}f", self.rd(a + 4, n * 20))
        return [(v[k * 5], v[k * 5 + 1], v[k * 5 + 2], v[k * 5 + 3], abs(v[k * 5 + 4])) for k in range(n)]

    def press(self, code):
        cx, cy, w, h = self.client()
        for x, y, bw, bh, c in self.buttons():
            if int(round(c)) == code:
                self.click(int((x + bw / 2) * w / 800), int((y + bh / 2) * h / 600))
                return True
        return False

    def end(self):
        if self.p.poll() is None:
            self.p.terminate()
            self.p.wait(10)


def aim(g, x, z, alt=40.0, pitch=-1.39):
    H = struct.unpack("<360000f", g.rd(HEIGHTS, 1440000))
    cam = g.u(CAMERA)
    c, r = int((x + 1200) / 4), int((1200 - z) / 4)
    g.wr(cam + 0x70, struct.pack("<3f", x, H[r * 600 + c] + alt, z))
    g.wr(YAW, struct.pack("<f", 0.0))
    g.wr(PITCH, struct.pack("<f", pitch))
    time.sleep(1.2)
    return H


def lists():
    """every saved object of the scratch copy: [(name, pos, look, up or None)]"""
    entries, _ = crpak.read_index(os.path.join(DST, "Data", "Objects.hdr"))
    pak = open(os.path.join(DST, "Data", "Objects.pak"), "rb").read()
    out = []
    for n, s, o in entries:
        if not n.lower().endswith("/staticobjects.obj"):
            continue
        t = bytes(b ^ 0x80 for b in pak[o:o + s]).decode("latin1").split("\r\n")
        i = 3
        while i + 2 < len(t) and not t[i].startswith("////"):
            def tri(l):
                g = lambda a, b: float(l[a:b].strip() or 0)
                return (g(32, 40), g(41, 49), g(50, len(l)))
            up = tri(t[i + 3]) if i + 3 < len(t) and t[i + 3].startswith("Object up direction:") else None
            out.append((t[i][32:], tri(t[i + 1]), tri(t[i + 2]), up))
            i += 4
    names = {n for n, _, _ in entries}
    return out, names


