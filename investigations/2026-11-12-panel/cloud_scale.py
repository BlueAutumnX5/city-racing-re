"""panini: the cloud layer drawn SKY_SCALE times bigger too (player 2026-11-13 screenshot: in daytime at a wide FOV the
clouds end in a curved seam at the left / right of the screen). The clouds (Data/Sky/Clouds.msh, sky+0x1f0) are drawn
by 0x00428590 with their own world matrix: identity at the camera, spun about Y (D3DXMatrixRotationY 0x0047a587 x
0x00479b04), SetTransform(WORLD) at 0x00428660 - never scaled, so the unit mesh near-clips at wide views exactly as
the dome did (fixed 2026-09-26 by PAN_SKY_CAVE). Fog is off for them (0x004285d5) and Z too, so a bigger mesh about
the camera looks the same, only unclipped."""
import io
p = r"D:\Projects Overflow\City Racing Work\racemod.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:70], t.count(a))
    t = t.replace(a, b)


rep("PAN_SKY_CAVE = MOD_VA + 0x900                    # 0x02701900\n",
    "PAN_SKY_CAVE = MOD_VA + 0x900                    # 0x02701900\n"
    "# 7b. the cloud layer (2026-11-13, player: a curved seam at the left / right in daytime at a wide FOV): Clouds.msh\n"
    "#    is drawn by 0x00428590 with its own matrix (identity at the camera x a slow spin about Y, SetTransform at\n"
    "#    0x00428660), never scaled, so it near-clipped like the dome did. Its 3x3 part is scaled by SKY_SCALE too (fog\n"
    "#    and Z are off for it: same look, no clip).\n"
    "PAN_CLOUD_CAVE = MOD_VA + 0x940                  # .. +0x9C0 (free gap between the sky cave and engineloop's)\n")

rep("    assert PAN_SKY_CAVE + len(sky) <= PAN_SKY_CAVE + 0x40\n",
    "    assert PAN_SKY_CAVE + len(sky) <= PAN_SKY_CAVE + 0x40\n"
    "    cloud = asm(f\"\"\"\n"
    "        mov eax, {k:#x}\n"
    "        movd xmm0, eax\n"
    + "".join(f"        movss xmm1, dword ptr [esp+{o:#x}]\n        mulss xmm1, xmm0\n        movss dword ptr [esp+{o:#x}], xmm1\n"
              for o in (0x64, 0x68, 0x6C, 0x74, 0x78, 0x7C, 0x84, 0x88, 0x8C))
    + "        mov eax, dword ptr [0x025a1824]\n"
    "        jmp 0x00428665\n"
    "    \"\"\", PAN_CLOUD_CAVE)\n"
    "    assert PAN_CLOUD_CAVE + len(cloud) <= PAN_CLOUD_CAVE + 0x80\n")

rep("            (PAN_SKY_CAVE, bytes(len(sky)), sky, \"sky dome scale\"),\n",
    "            (PAN_SKY_CAVE, bytes(len(sky)), sky, \"sky dome scale\"),\n"
    "            (0x00428660, bytes.fromhex(\"a124185a02\"), jmp(0x00428660, PAN_CLOUD_CAVE, 5),\n"
    "             f\"cloud layer drawn {SKY_SCALE:g}x bigger too (it near-clipped at wide views)\"),\n"
    "            (PAN_CLOUD_CAVE, bytes(len(cloud)), cloud, \"cloud layer scale\"),\n")
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("cloud scale done")
