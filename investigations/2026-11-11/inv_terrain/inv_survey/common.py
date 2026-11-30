import os, sys, struct, hashlib
WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
import crpak

ED = r"D:\Projects Overflow\City Racing Editor\Data"
ST = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
RE = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data"
OUT = os.path.dirname(os.path.abspath(__file__))
N = 600


def pmap(data, arc):
    entries, _ = crpak.read_index(os.path.join(data, arc + ".hdr"))
    out = {}
    with open(os.path.join(data, arc + ".pak"), "rb") as f:
        for n, s, o in entries:
            f.seek(o)
            out[n] = f.read(s)
    return out


def cx(col):
    return -1200 + (col + .5) * 4


def cz(row):
    return 1200 - (row + .5) * 4


def cell_of(x, z):
    return int((x + 1200) // 4), int((1200 - z) // 4)


def sha(b):
    return hashlib.sha256(b).hexdigest()[:16]
