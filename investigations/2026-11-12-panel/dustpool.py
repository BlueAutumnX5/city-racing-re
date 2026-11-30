"""Player 2026-11-13: "the dust is now disappears when there are many cars. Maybe any way to increase that 256 puffs thing
to 2048?" - the dust / tyre-smoke pool 256 -> 2048, inside `linger`. .crhl grows a zero-filled tail (HL_VSIZE
0x121000 -> 0x161000; .crtm follows it, every .crtm address is TM_VA-relative) for the records and the visible list."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:80], s.count(old))
    s = s.replace(old, new)


rep("HL_VSIZE = 0x121000\n",
    "HL_VSIZE = 0x161000                              # 0x121000 + 0x40000 zero-filled tail: linger's dust pool (11-13)\n")

rep("""LG_SMOKE_BITS = struct.unpack("<I", struct.pack("<f", LG_SMOKE_S))[0] + 1   # one float step up: smoke's own key
""", """LG_SMOKE_BITS = struct.unpack("<I", struct.pack("<f", LG_SMOKE_S))[0] + 1   # one float step up: smoke's own key
# The pool 256 -> LG_N (player 2026-11-13: "the dust is now disappears when there are many cars ... increase that 256
# puffs thing to 2048?"). The records (0x60 each) and the visible list (one pointer each) move to .crhl's zero tail
# (HL_VSIZE grew by 0x40000); the draw is indexed quads - dust vertex buffer [mgr+0x10] (4 vertices x 0x30 a puff) and
# the shared index buffer [mgr+0x18] (6 x 16-bit a puff) - filled from CPU templates the builder 0x0041cf.. makes for
# 256 quads (loop end `cmp dx, 0x401`, vertex 4n+1); all grow to LG_N (8192 vertices: still 16-bit indices). The
# other two particle vertex buffers ([+0xc], [+0x14]) keep 0xC000 and copy the template's first 0xC000 bytes as before.
#   0x0041cfe0 / 0x0041cfef template mallocs 0xC000 / 0xC00; 0x0041d38d the builder's end; 0x0041d3e3 / 0x0041d469 /
#   0x0041d4c3 dust VB create / lock / copy 0xC000; 0x0041d424 / 0x0041d49e IB create / lock 0xC00; 0x0041d4e3 IB copy
#   0x300 dwords; records: 0x0041d5a9 / 0x0041d5ae clear, 0x0041d682 add, 0x0041f06c + 0x0041f0b7 the constructor
#   (0x20 x 8 records), 0x0041f7a5 / 0x0041f7e5 update + compaction; visible list 0x0041d77c draw, 0x0041f7bd update;
#   the cap 0x100 in LG_RECYC. DrawIndexedPrimitive takes count x 4 / x 2 (0x0041e2e5): no cap.
LG_N = 2048
LG_POOL = HL_VA + 0x121000                       # LG_N x 0x60 records (the old .crhl end)
LG_VIS = LG_POOL + LG_N * 0x60                   # LG_N pointers
assert LG_VIS + 4 * LG_N <= HL_VA + HL_VSIZE
""")

rep("""    recyc = _s2asm(f\"\"\"
        cmp eax, 0x100
        jb 0x0041d65d
        mov eax, dword ptr [{LG_RR:#x}]
        inc eax
        and eax, 0xff""", """    recyc = _s2asm(f\"\"\"
        cmp eax, {LG_N:#x}
        jb 0x0041d65d
        mov eax, dword ptr [{LG_RR:#x}]
        inc eax
        and eax, {LG_N - 1:#x}""")

rep("""        (LG_DATA, bytes(len(data) + 4), data + bytes(4), "linger: lives, fade windows, re-use slot"),
    ]
""", """        (LG_DATA, bytes(len(data) + 4), data + bytes(4), "linger: lives, fade windows, re-use slot"),
    ] + _lg_pool()


def _lg_pool():
    P = lambda v: struct.pack("<I", v)
    n, rec = LG_N, LG_N * 0x60
    return [
        (0x0041CFE0, bytes.fromhex("6800c00000"), b"\\x68" + P(n * 0xC0), f"dust pool: the vertex template for {n} puffs"),
        (0x0041CFEF, bytes.fromhex("68000c0000"), b"\\x68" + P(n * 12), f"dust pool: the index template for {n} puffs"),
        (0x0041D38D, bytes.fromhex("b901040000"), b"\\xb9" + P(4 * n + 1), f"dust pool: the template builder makes {n} quads"),
        (0x0041D3E3, bytes.fromhex("6800c00000"), b"\\x68" + P(n * 0xC0), "dust pool: the dust vertex buffer's size"),
        (0x0041D424, bytes.fromhex("68000c0000"), b"\\x68" + P(n * 12), "dust pool: the index buffer's size"),
        (0x0041D469, bytes.fromhex("6800c00000"), b"\\x68" + P(n * 0xC0), "dust pool: lock the whole dust vertex buffer"),
        (0x0041D49E, bytes.fromhex("68000c0000"), b"\\x68" + P(n * 12), "dust pool: lock the whole index buffer"),
        (0x0041D4C3, bytes.fromhex("6800c00000"), b"\\x68" + P(n * 0xC0), "dust pool: fill the whole dust vertex buffer"),
        (0x0041D4E3, bytes.fromhex("b900030000"), b"\\xb9" + P(n * 3), "dust pool: fill the whole index buffer"),
        (0x0041D5A9, bytes.fromhex("6800600000"), b"\\x68" + P(rec), "dust pool: clear all the records"),
        (0x0041D5AE, bytes.fromhex("8d8e28660000"), b"\\xb9" + P(LG_POOL) + b"\\x90", "dust pool: the records' new home"),
        (0x0041D682, bytes.fromhex("8d940a28660000"), b"\\x8d\\x92" + P(LG_POOL) + b"\\x90", "dust pool: add a puff"),
        (0x0041F06C, bytes.fromhex("8daa28660000"), b"\\xbd" + P(LG_POOL) + b"\\x90", "dust pool: the constructor's records"),
        (0x0041F0B7, bytes.fromhex("c744241420000000"), bytes.fromhex("c7442414") + P(n // 8),
         "dust pool: the constructor sets up every record (8 a turn)"),
        (0x0041F7A5, bytes.fromhex("8dab28660000"), b"\\xbd" + P(LG_POOL) + b"\\x90", "dust pool: the update's records"),
        (0x0041F7E5, bytes.fromhex("8db419c8650000"), b"\\x8d\\xb1" + P(LG_POOL - 0x60) + b"\\x90",
         "dust pool: the compaction's last record"),
        (0x0041D77C, bytes.fromhex("8d9f28620000"), b"\\xbb" + P(LG_VIS) + b"\\x90", "dust pool: the draw's visible list"),
        (0x0041F7BD, bytes.fromhex("8d8328620000"), b"\\xb8" + P(LG_VIS) + b"\\x90", "dust pool: the update's visible list"),
    ]
""")
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))

q = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = open(q, "rb").read().decode("utf-8")
old = ('"The game has room for 256 puffs. In a long slide with many cars the oldest puffs make room "\n'
       '               "for new ones, so the smoke at your wheels never stops. Needed by Tyre smoke on asphalt."),')
assert old in t
t = t.replace(old, '"Room for 2048 puffs (the game had 256), so dust stays even with many cars on dirt. If it ever "\n'
                   '               "fills, the oldest puffs make room for new ones. Needed by Tyre smoke on asphalt."),')
open(q, "wb").write(t.encode("utf-8"))
print("dust pool in linger")
