"""Q5 (player 2026-11-12/13: "the turn signal corona, even when off, has bigger corona when the traffic car is far, and to
the left/right of the screen"; modal 11-13: "From 50 Meters"): the amber set's coronas stop growing at 50 m."""
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:80], s.count(old))
    s = s.replace(old, new)


rep("""BLINK_SIZE_RANGE, BLINK_SIZE_DEFAULT = (1.0, 3.0), 1.5      # player 11-06: "make the corona a bit bigger"
""", """BLINK_SIZE_RANGE, BLINK_SIZE_DEFAULT = (1.0, 3.0), 1.5      # player 11-06: "make the corona a bit bigger"
# Far amber glow (player 11-13 modal "From 50 Meters"): every vehicle corona grows with distance to keep its SCREEN size
# (0x00414203: size x 1 + (d - 8) / 14.4, d = [obj+0xa24], no cap for class 0x800), so far traffic at the edges of a
# wide (Panini) view showed amber fireballs bigger than the cars. Inside the turn-signal door (BLINK_FLAG on = the
# amber set is drawing) a car's growth stops at BLINK_FAR_M: further away the glow keeps its real size and shrinks on
# screen like a lamp. Hook 0x00414218 `subss xmm1,xmm2; mulss xmm1,[0x568f38]` (12 bytes, eax = the class); the view
# extra's lamp-post cap at 0x00414224 follows unchanged. Headlights / tail lights keep their glare.
BLINK_FAR_M = 50.0
BLINK_FAR_CAVE = HL_VA + 0x1DA00                 # .. +0x1DA40 (free gap after linger's data)
BLINK_FAR_K = HL_VA + 0x1DA40                    # float: (BLINK_FAR_M - 8) / 14.4
""")
rep("""    return [
        (0x00414E0F, bytes.fromhex("f30f10865c010000"), _s2jmp(0x00414E0F, BLINK_SZ, 8),""",
    """    far = _s2asm(f\"\"\"
        subss xmm1, xmm2
        mulss xmm1, dword ptr [0x00568f38]
        cmp eax, 0x800
        jne grow
        cmp dword ptr [{BLINK_FLAG:#x}], 0
        je grow
        minss xmm1, dword ptr [{BLINK_FAR_K:#x}]
    grow:
        jmp 0x00414224
    \"\"\", BLINK_FAR_CAVE, BLINK_FAR_K)
    return [
        (0x00414218, bytes.fromhex("f30f5ccaf30f590d388f5600"), _s2jmp(0x00414218, BLINK_FAR_CAVE, 12),
         f"amber lamps: a car's corona stops growing at {BLINK_FAR_M:g} m (shrinks on screen further away)"),
        (BLINK_FAR_CAVE, bytes(len(far)), far, f"far amber cave ({len(far)} bytes)"),
        (BLINK_FAR_K, bytes(4), struct.pack("<f", (BLINK_FAR_M - 8.0) / 14.4),
         f"far amber cap (d - 8) / 14.4 at {BLINK_FAR_M:g} m"),
        (0x00414E0F, bytes.fromhex("f30f10865c010000"), _s2jmp(0x00414E0F, BLINK_SZ, 8),""")
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))
print("amber far cap in blinkers")
