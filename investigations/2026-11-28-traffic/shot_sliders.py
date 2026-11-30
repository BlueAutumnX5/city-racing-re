r"""shot_realtime.py - a picture of the panel's Real-Time tab (nothing pressed, nothing written): panel_realtime.png here.
The panel shows on screen for ~3 s (topmost), then closes."""
import ctypes
import ctypes.wintypes as wt
import os
import struct
import sys
import time
import zlib

WORK = r"D:\Projects Overflow\City Racing Work"
OUT = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, WORK)
import crpanel  # noqa: E402

crpanel.dpi_aware()
u32, g32 = ctypes.windll.user32, ctypes.windll.gdi32


def grab(x, y, w, h, path):
    hdc = u32.GetDC(0)
    mdc = g32.CreateCompatibleDC(hdc)
    bmp = g32.CreateCompatibleBitmap(hdc, w, h)
    g32.SelectObject(mdc, bmp)
    g32.BitBlt(mdc, 0, 0, w, h, hdc, x, y, 0x00CC0020)

    class BIH(ctypes.Structure):
        _fields_ = [("biSize", wt.DWORD), ("biWidth", ctypes.c_long), ("biHeight", ctypes.c_long),
                    ("biPlanes", wt.WORD), ("biBitCount", wt.WORD), ("biCompression", wt.DWORD),
                    ("biSizeImage", wt.DWORD), ("a", ctypes.c_long), ("b", ctypes.c_long),
                    ("c", wt.DWORD), ("d", wt.DWORD)]
    bi = BIH(ctypes.sizeof(BIH), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    buf = ctypes.create_string_buffer(w * h * 4)
    g32.GetDIBits(mdc, bmp, 0, h, buf, ctypes.byref(bi), 0)
    g32.DeleteObject(bmp)
    g32.DeleteDC(mdc)
    u32.ReleaseDC(0, hdc)
    raw = bytearray()
    px = buf.raw
    for row in range(h):
        raw.append(0)
        line = px[row * w * 4:(row + 1) * w * 4]
        rgb = bytearray(w * 3)
        rgb[0::3] = line[2::4]
        rgb[1::3] = line[1::4]
        rgb[2::3] = line[0::4]
        raw += rgb

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                           + chunk(b"IDAT", zlib.compress(bytes(raw), 6)) + chunk(b"IEND", b""))


app = crpanel.Panel()


def pump(sec):
    end = time.time() + sec
    while time.time() < end:
        app.update()
        time.sleep(0.02)


idx = 0
app.nb.select(idx)
pump(1.0)
c, inner = app._scrollers[0]
w = [x for x in app.cbs if x == 'view']
if w:
    y = app.cbs['view'].winfo_rooty() - inner.winfo_rooty()
    c.yview_moveto(max(0.0, (y - 60) / max(1, inner.winfo_reqheight())))
pump(0.8)
app.lift()
app.attributes("-topmost", True)
pump(0.4)
grab(app.winfo_rootx(), app.winfo_rooty(), app.winfo_width(), app.winfo_height(),
     os.path.join(OUT, "panel_sliders.png"))
app.attributes("-topmost", False)
print("shot")
app.destroy()

