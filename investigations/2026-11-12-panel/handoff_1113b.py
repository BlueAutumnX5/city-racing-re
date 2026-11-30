"""Handoff before the player's 2nd /compact of 2026-11-13 (afternoon)."""
import io
M = r"C:\Users\USER\.claude\projects\C--Program-Files--x86--GameTop-com-City-Racing-RE\memory"
W = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-12-panel\README.txt"
h = io.open(M + r"\city-racing-handoff.md", encoding="utf-8").read()
start = h.index("## CURRENT (2026-11-13 ~05:00, before the player's /compact)")
end = h.index("## STANDING RULES")
old = h[start:end]
hist = io.open(M + r"\city-racing-handoff-history.md", encoding="utf-8").read()
mark = "Newest first. Facts here may be superseded; topic memories hold the living details.\n"
assert mark in hist
hist = hist.replace(mark, mark + "\n" + old.replace("## CURRENT (2026-11-13 ~05:00, before the player's /compact)",
                                                     "## STATE 2026-11-13 ~05:00 (superseded 2026-11-13 afternoon)") + "\n", 1)
io.open(M + r"\city-racing-handoff-history.md", "w", encoding="utf-8").write(hist)

new = r"""## CURRENT (2026-11-13 afternoon, before the player's 2nd /compact)
**Everything of 11-13 is logged step by step in D:\Projects Overflow\City Racing Work\investigations\2026-11-12-panel\README.txt (+ investigations\2026-11-13-carlimit\AUDIT.txt). Read it first.**

**Installed (player's Apply ~midday 11-13; re-hash before claiming):** RE game.exe c53adeec7c6d4c11 (incl. carlimit Car limit 128, Traffic cars 110, trafspread, linger, hudkey, amber 50 m), crdrive.dll 4c6e4cc2. NOT PLAYED YET (player at work; tests after the shift).
**Built, waiting for the player's NEXT Apply:** `boardbridge` (Miscellaneous "Billboards near bridges", Margin 60) - player must TICK it; crdrive.dll e7915c21bf1e8fd9 (echo: screech echo stops on grip + "Natural city sound"). Dry with the saved set + boardbridge: b7e2636e735a4f35 self-check OK.

**Done 11-13 (all emulator-proven; checks in checkall --quick, 21 groups ALL GOOD):**
- G key (hudkey): G = everything -> no stats -> clean picture (overlay gate OV_SHOW, HUD parts 0x0046b3b1, arrow 0x0045ea60). Player CONFIRMED live. H horn = the game's PlayHorn 0x0046d3f0 (stock rotation, player: keep shipped behaviour) - CONFIRMED live.
- linger: smoke 40 % / x1.2 / 12 s (fade last 4 s), dirt dust 12 s (fade last 11 s), fade cave keyed by life bits, dust POOL 256 -> 2048 in .crhl tail (HL_VSIZE 0x121000 -> 0x161000; lingercheck 11/11).
- blinkers: amber corona growth capped at 50 m (0x00414218; amberfarcheck 5/5).
- drivesim2 fixed 69/69 (harness drift: stock_names, KUSER page, drive-off, accepted 0-100 times).
- Traffic: trafspread (new cars anywhere 60 m..spawn, even per area; trafspreadcheck 11/11), Traffic cars slider (0x00442dab = N-12, 10..252), "See further" renamed "Traffic Behavior" and moved to AI Behavior; player keeps spawn 280 / despawn 300 / render 300 on purpose (racers' mess stays).
- carlimit: 64-slot car list moved (CL_LIST .crhl +0x153000), 34 relocated site caves (gen_sites.py table), cap, memset, 3 absolute, racerfree re-aimed + clpolice (ORDER_LAST stacking); glow A 60000; crdrive LAMP_SLOTS 256; carlimitcheck 12/12 (408 differential runs). Player to test FPS (Stutter Profiler) at 128 / 160.
- boardbridge (see above; boardbridgecheck 28/28). Echo parts 1+2 (see above; cargo 78/78, echocheck 12/12).

**PENDING (player asked the list 11-13; WAIT for their pick/order before starting):** Queued: (1) race-arrow SIZE at wide Panini FOV (optional, options modal). Parked: (2) police chasing AI cars, (3) balance options + watched AI race, (4) realistic HOLD-H horn (crdrive loop + GetAsyncKeyState), (5) torque-converter overrun slip, (6) turbo upgrade (cut content), (7) dirt grip / per-surface dust (factory for now), (8) deeper Thunder dip (only if player feels it), (9) per-car reverse-lamp spots, (10) General Panini, (11) higher kerbs from an older game version (DOWNLOAD needs OK: link + file name), (12) fly camera without Esc quit, (13) Editor exe GPU preference (player's own Windows setting), (14) flood-copy water-drag test, (15) Milestone 4 island/cars/textures, (16) import outside meshes. NOT: peds on bridges. My suggested order: 1, 4, 5, 2, 9, 12.
Virtual display: inactive (only DISPLAY1); enabling it = a Windows display setting -> the player's job; no live tests that take the foreground while they work.

"""
h = h[:start] + new + h[end:]
import re
h = re.sub(r'description: "READ FIRST:[^"]*"',
           'description: "READ FIRST: 2026-11-13 afternoon - carlimit/trafspread/linger 2048/hudkey/horn/amber cap applied (not played); boardbridge + echo DLL built awaiting Apply; PENDING list inside, wait for the player\'s pick; log = investigations/2026-11-12-panel/README.txt"', h, count=1)
io.open(M + r"\city-racing-handoff.md", "w", encoding="utf-8").write(h)

add = {
    r"\city-racing-view-distances.md": "\n## 2026-11-13 traffic: spread spawns + car limit\n"
        "New cars land on a RING (0x00442e84 reads ring 0x569a58 per attempt): `trafspread` draws D = sqrt(60^2 + u(S^2-60^2)) (own xorshift). Traffic cars slider = lea disp 0x00442dab (N-12). `carlimit`: the 64-slot list (traffic manager 0x02649368 +0x28, count +0x128, target +0x12c) moved to .crhl +0x153000, 35 list instructions in 22 manager functions relocated (investigations\\2026-11-13-carlimit\\AUDIT.txt), create cap 0x004400f4, racerfree/morepolice re-aimed (ORDER_LAST stacking). Player keeps spawn 280 / despawn 300 / render 300 (racers' mess stays for the next lap).\n",
    r"\city-racing-audio-physics.md": "\n## 2026-11-13 echo rework + horn\n"
        "Screech: game 0x00439bce skid -> 0x0046d310 (voice -> [car+0x7ff4]), grip -> 0x0046d750 stop; crdrive echo screech copies now stop their delay after (screech_follow). \"Natural city sound\": LOSS_BUILDING -400, LOSS_TERRAIN -800, AIR -0.5 mB/m extra path, late echo voice = dull copy, twin = street wash when clear (at the ears, -10 dB, +40 ms). Horn: PlayHorn 0x0046d3f0 (thiscall CAudioManager, car; traffic rotation +0x4490, police +0x4494), H via crdrive cr_key. Dust/smoke particle pool: manager 0x026c3500 (records +0x6628, count +0xc628, vis list +0x6228, VB [+0x10], IB [+0x18]) -> 2048 by `linger`.\n",
    r"\city-racing-stage2-extras.md": "\n## 2026-11-13 extras\n"
        "hudkey (G cycles overlay/HUD; HK_* .crhl +0x1D800), linger (+0x1D900; pool 2048 in the .crhl tail), trafspread (+0x1DB00), boardbridge (+0x1DC00: bridge FOOTPRINT test for the race offer's 3 calls 0x004406b8 / 0x00440730 / 0x00440764 instead of 0x00453fc0's ball), carlimit (caves +0x1F200..), blinkers far amber cap (+0x1DA00). .crhl HL_VSIZE 0x161000 (zero tail from +0x121000: dust pool, vis list, car list).\n",
}
for name, text in add.items():
    p = M + name
    s = io.open(p, encoding="utf-8").read()
    if text.strip()[:30] not in s:
        io.open(p, "w", encoding="utf-8").write(s.rstrip("\n") + "\n" + text)
mi = io.open(M + r"\MEMORY.md", encoding="utf-8").read()
mi = re.sub(r"- \[City Racing HANDOFF — read first\]\(city-racing-handoff\.md\) — [^\n]*",
            "- [City Racing HANDOFF — read first](city-racing-handoff.md) — 2026-11-13 afternoon: carlimit/traffic/linger/hudkey applied (not played); boardbridge + echo DLL await Apply; pending list = wait for the player's pick", mi, count=1)
io.open(M + r"\MEMORY.md", "w", encoding="utf-8").write(mi)
io.open(W, "a", encoding="utf-8").write("\nHANDOFF written 2026-11-13 afternoon (player's 2nd /compact; next = wait for their pick from the pending list).\n")
print("handoff", len(h), "history", len(hist))
