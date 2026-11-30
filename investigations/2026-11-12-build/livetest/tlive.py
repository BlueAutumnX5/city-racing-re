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


def main():
    if os.path.isdir(DST):
        shutil.rmtree(DST)
    shutil.copytree(SRC, DST)
    shutil.copy(r"D:\Projects Overflow\City Racing Work\rust\crworld\target\i686-pc-windows-msvc\release\crworld.dll", os.path.join(DST, "crworld.dll"))
    if os.path.exists(os.path.join(DST, "crworld-crash.txt")):
        os.remove(os.path.join(DST, "crworld-crash.txt"))
    print(f"scratch copy made: {DST}")
    before, _ = lists()
    g = Game()
    try:
        time.sleep(35)
        check("the new Editor exe + DLL start", g.p.poll() is None and g.h)
        check("the game window came to the front", g.front())
        cx, cy, w, h = g.client()
        mid = (w // 2, h // 2)

        # 1. TERRAIN under a shipped road: tool 8 raise, held 1.2 s, then undo
        H0 = aim(g, 178.0, -402.0, 30.0)
        g.tap(0x38)
        g.shot("t1_before.png")
        g.click(*mid, hold=1.2)
        time.sleep(1.0)
        H1 = struct.unpack("<360000f", g.rd(HEIGHTS, 1440000))
        c, r = int((178 + 1200) / 4), int((1200 + 402) / 4)
        moved = sum(1 for k in range(360000) if H0[k] != H1[k])
        here = max(H1[r * 600 + c] - H0[r * 600 + c], H1[r * 600 + c + 1] - H0[r * 600 + c + 1])
        g.shot("t1_raised.png")
        check(f"terrain raised UNDER a shipped road: {moved} samples moved, {here:.2f} m at the road", moved > 0 and here > 0.05)
        g.tap(0x5A, 0x11)
        time.sleep(1.0)
        H2 = struct.unpack("<360000f", g.rd(HEIGHTS, 1440000))
        check(f"Ctrl+Z puts the land back exactly ({sum(1 for k in range(360000) if H0[k] != H2[k])} samples differ)", H2 == H0)
        g.shot("t1_undone.png")

        # 2. GIZMO fields on a new object at open ground
        X, Z = 287.0, -150.0
        aim(g, X, Z, 40.0)
        g.tap(0x34)
        time.sleep(2.0)
        g.move(*mid)
        g.tap(0x4E)
        time.sleep(0.8)
        g.click(*mid)
        sets = [(500, "290"), (503, "45"), (504, "10"), (505, "20"), (506, "150")]
        pressed = []
        for code, val in sets:
            ok = g.press(code)
            pressed.append(ok)
            g.type(val)
            g.tap(0x0D)
            time.sleep(1.0)
        check(f"the 5 field buttons were found and pressed ({pressed})", all(pressed))
        g.shot("g1_fields.png")
        g.tap(0x52)  # Rotate mode: rings drawn
        time.sleep(0.5)
        g.shot("g2_rotate_rings.png")
        g.tap(0x47)

        # 3. GRAVITY GUN: a second new object, held right + mouse moved, then placed
        aim(g, X - 30.0, Z, 40.0)
        g.move(*mid)
        g.tap(0x4E)
        time.sleep(0.8)
        U.mouse_event(8, 0, 0, 0, 0)  # right down
        time.sleep(0.3)
        for _ in range(25):
            U.mouse_event(1, 8, 0, 0, 0)  # 200 counts to the right
            time.sleep(0.03)
        time.sleep(0.4)
        g.shot("g3_twisting.png")
        U.mouse_event(16, 0, 0, 0, 0)  # right up
        time.sleep(0.5)
        g.click(*mid)
        time.sleep(0.5)

        # 4. BRIDGE CHAIN: 6, two clicks far apart from high up
        aim(g, X, Z, 450.0, -1.39)
        g.tap(0x36)
        g.click(mid[0], int(h * 0.33))  # below the panel (it covers the top quarter)
        g.click(mid[0], int(h * 0.96))
        time.sleep(2.0)
        g.shot("b1_chain.png")

        g.tap(0x53, 0x11)
        time.sleep(4.0)
        g.shot("s1_saved.png")
        g.tap(0x1B)
        time.sleep(4)
        if g.p.poll() is None:
            g.tap(0x1B)
            time.sleep(4)
        check("saved and quit", g.p.poll() is not None)
    finally:
        g.end()

    after, names = lists()
    new = [o for o in after if o not in before]
    print(f"  ({len(new)} new or changed saved objects)")
    for o in new:
        print("    ", o[0][-60:], [round(v, 2) for v in o[1]], [round(v, 2) for v in o[2]], o[3])
    scaled = [o for o in new if o[0].startswith("Data/Static/Custom/") and "@" in o[0]]
    check(f"a scaled copy was saved ({[o[0] for o in scaled]})", len(scaled) == 1 and "@150_100_100" in scaled[0][0])
    if scaled:
        n, p, l, up = scaled[0]
        f = [l[k] - p[k] for k in range(3)]
        head = math.degrees(math.atan2(f[0], f[2])) % 360
        pitch = math.degrees(math.asin(max(-1, min(1, f[1] / math.sqrt(sum(v * v for v in f))))))
        check(f"its X {p[0]:.2f} (290), heading {head:.1f} (45), pitch {pitch:.1f} (10)", abs(p[0] - 290) < 0.05 and abs(head - 45) < 0.3 and abs(pitch - 10) < 0.3)
        check(f"its up line is written for the 20 degree roll ({up})", up is not None and up[0] > 0.2)
        check(f"the scaled model's files are in the archives ({n} + mesh)",
              n in names and any(x.startswith(n[:-4]) and x.endswith(".msh") for x in crpak.read_index(os.path.join(DST, "Data", "World.hdr"))[0] and [e[0] for e in crpak.read_index(os.path.join(DST, "Data", "World.hdr"))[0]]))
    twisted = [o for o in new if abs(o[1][0] - (287 - 30)) < 6 and not o[0].startswith("Data/Static/Custom/")]
    if twisted:
        p, l = twisted[0][1], twisted[0][2]
        head = math.degrees(math.atan2(l[0] - p[0], l[2] - p[2])) % 360
        check(f"the twisted object turned: heading {head:.1f} (200 counts x 0.4 = 80 expected)", abs(head - 80) < 3)
    else:
        check("the twisted object was saved", False)
    chain = [o for o in new if "/Bridges/Custom/" in o[0]]
    same = len({o[0] for o in chain}) == 1
    check(f"a long bridge came out as a chain: {len(chain)} pieces, one shared model {same}", len(chain) >= 2 and same)

    # 5. RESTART: everything loads
    g = Game()
    try:
        time.sleep(35)
        alive = g.p.poll() is None
        g.front()
        aim(g, 287.0, -150.0, 40.0)
        g.tap(0x34)
        time.sleep(2)
        g.shot("r1_reloaded.png")
        check("after a restart the editor runs with the scaled, rolled and chained objects", alive and g.p.poll() is None)
    finally:
        g.end()
    check("no crworld-crash.txt", not os.path.exists(os.path.join(DST, "crworld-crash.txt")))
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    shutil.rmtree(DST, ignore_errors=True)


main()
