"""Handoff before the player's /compact, 2026-11-13 ~05:00 (player: "I will apply what we done, test it, while I /compact
you, then after that you do all the Queued and Parked ones (Except peds on bridges)")."""
import io
M = r"C:\Users\USER\.claude\projects\C--Program-Files--x86--GameTop-com-City-Racing-RE\memory"
W = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-12-panel\README.txt"

h = io.open(M + r"\city-racing-handoff.md", encoding="utf-8").read()
start = h.index("## CURRENT (2026-11-12 ~22:00, before the player's /compact)")
end = h.index("## STANDING RULES")
old = h[start:end]
hist = io.open(M + r"\city-racing-handoff-history.md", encoding="utf-8").read()
mark = "Newest first. Facts here may be superseded; topic memories hold the living details.\n"
assert mark in hist
hist = hist.replace(mark, mark + "\n" + old.replace("## CURRENT (2026-11-12 ~22:00, before the player's /compact)",
                                                     "## STATE 2026-11-12 ~22:00 (superseded 2026-11-13)") + "\n", 1)
io.open(M + r"\city-racing-handoff-history.md", "w", encoding="utf-8").write(hist)

new = r"""## CURRENT (2026-11-13 ~05:00, before the player's /compact)
**Every step of 11-12 night / 11-13 is logged in D:\Projects Overflow\City Racing Work\investigations\2026-11-12-panel\README.txt (scripts, backups, numbers). Read it first.**

**Installed / waiting (re-hash before claiming anything):**
- Player is APPLYING now (after /compact they test): RE game.exe from their Apply (dry build of the saved set was ea1b14d0677203fb; their real Apply adds Object roll + "Stock routes + A* fix", so expect another hash). crdrive.dll fc322616707a7df7 waits for that Apply (manual realism; installed before it: 7c2d.., 48c7.. builds were never all applied - re-hash).
- World Editor copy: crworld.dll adbf2c649c2c9a7f INSTALLED 11-13 (new GUI; backup of the old d814a83c in backups\editor-gui-2026-11-13). game.exe there unchanged (DADBC6A6..).
- Launchers: rust\crlaunch -> "RE Control Panel.exe" / "World Editor.exe" (GUI subsystem, no console: the player's Windows Terminal has closeOnExit never). Desktop "City Racing RE CP" -> RE Control Panel.exe.

**Done 11-12 night / 11-13 (details: README above + topic memories):**
- RE Control Panel tidy: tabs AI Behavior / Screen / Driving Dynamics / Sound / The World / Lighting / Miscellaneous / pictures, rows A-Z (TABS table, az()), Start the game + Start World Editor buttons, panelcheck_tidy.py 23/23.
- birdcam v2: bird view = chase view 3 + BC_ON (HUD only draws in views 1..3), heading-up, no spin, Height/Tilt sliders (15 m / 47 deg); race arrow re-aimed in the bird view (BA_CAVE); race arrow height follows the Panini FOV (panini.ARROW_HEIGHT 82 %, PAN_ARROW); clouds scaled x10 (PAN_CLOUD_CAVE, the daytime edge seam). birdcheck 30/30, arrowcheck 21/21, paninicheck 56/56.
- Gearboxes (crdrive): automatics two-phase realistic shifts (Thunder 0.90 s, Galant 0.60, Rover 0.30; torque phase SHIFT_HOLD 0.27 on the old gear's revs, inertia S-curve, shift_bump push), real converter launch (pull x (eng/stall)^2, flare at own pace), Thunder shift point kept 80 %. Manuals: no rev snap, revs fall with the clutch in, clutch-out sync nudge, your downshifts auto-blipped, PLAYER_MANUAL_SHIFT 0.30, AI skill draws blip + clutch harshness per shift, Uber F1 head nod, clutch DUMP now gains 2-4.5 km/h (SYNC_DUMP, no cut while slipping). cargo 77/77; old-vs-new traces in the README (automatics bit-identical after the manual step).
- World Editor GUI: top toolbar with 16 pixel-art icons (icons.rs), right inspector (para() phrase-wrap), status bar, F1 help, F2 hide (was F1), grey + amber palette. crworld 151/151, live-checked on the scratch copy.

**NEXT (player 2026-11-13: "do all the Queued and Parked ones (Except peds on bridges)") - one at a time, modal + alarm for anything visible, QA each:**
QUEUED: (1) G hides the top-left stats (overlay gate 0x0040264a; key via crdrive cr_key door 0x0045677e - needs a flag the overlay cave reads), (2) H horn (first: does the game have a horn sound? if big, say so), (3) tyre smoke stronger + longer (tyresmoke extra), (4) shipped dust / dirt particles last longer, (5) turn-signal corona too big/bright on far cars at the screen edges (Panini edge? min size? blinkers BLINK_SIZE 1.5), (6) optional race-arrow SIZE at wide FOV (offer), (7) drivesim2.py section 2 crashes UC_ERR_FETCH_UNMAPPED even with the old DLL (harness drift since 11-07).
PARKED, now wanted: billboards near bridges ("Measure to the deck" + margin slider 0..60 m, sphere test 0x453fc0 blocks within r+60); ECHO rework (screech echo plays out after grip returns; general echo "faker"); police chasing AI cars (chase handler 0x0043cda0, wanted meter 0x012d044c player-only); raise the 60-car limit; dirt grip / per-surface dust + slowdown (Surfaces extra); torque-converter overrun slip; turbo upgrade (cut content); balance modal + watched race; higher kerbs via an OLDER game version (DOWNLOAD NEEDS THE PLAYER'S OK: show link + file name); per-car reverse-lamp spots (lamps.rs REV_SPOT); General Panini (vertical squeeze); flood copy water-drag test; fly camera without Esc quit; Editor exe GPU preference (Intel vs RTX); Milestone 4 island / cars / textures; import outside meshes. NOT: peds on bridges.
Also possible: Thunder dip deeper if the player still feels "pulls a lot" in shifts (shift_floor 0.75).

"""
h = h[:start] + new + h[end:]
h = h.replace('description: "READ FIRST: 2026-11-12 night - World Editor build DONE + installed in the Editor copy (DLL D814A83C, exe DADBC6A6); RE game 18D2B8BD (tallland+linkpath); player to tick Object roll + A* fix; NEXT JOB = tidy RE Control Panel (alphabetical, wrong tabs, no lingering terminal)"',
              'description: "READ FIRST: 2026-11-13 - panel tidy, birdcam v2, arrow, clouds, realistic gearboxes, new World Editor GUI all built; player applying; NEXT = every queued + parked item except peds on bridges (list inside); log = investigations/2026-11-12-panel/README.txt"')
assert "2026-11-13 - panel tidy" in h
io.open(M + r"\city-racing-handoff.md", "w", encoding="utf-8").write(h)

# topic memories: short dated sections
add = {
    r"\city-racing-drivetrain.md": "\n## 2026-11-13 realistic shifts (crdrive; README investigations\\2026-11-12-panel)\n"
        "Automatics: two phases (SHIFT_HOLD 0.27 torque phase on the OLD gear's revs + pull old->dip shift_floor; inertia S-curve, engine held LOCK_MANUAL on the path; shift_bump push 4q(1-q)); Thunder 0.90 s dip .75 push 1.15, Galant 0.60 .80 1.05, Rover 0.30 .85 1.00 (sources: shift-control patents, ZF 6HP ~200 ms best). Converter launch: engine flares free to stall, pull x (eng/stall)^2. Thunder up_full stays 0.80. Earlier 11-13 AUTO_SLUR exponential = WRONG feel (revs fell fastest at once). "
        "Manuals: clutch in for the shift, revs fall free (up) / blip (down: player always, F1 always, AI by skill), clutch-out via the flywheel sync (ENGAGE_SMOOTH 6 / SLOPPY 16 / ROBOT 14 /s), PLAYER_MANUAL_SHIFT 0.30; dump = released clutch with eng > rc + 0.25 on gas -> SYNC_DUMP 30 and no fuel cut while it slips (+2..4.5 km/h at 0.5 s; before it LOST speed). State.cur_g/from_g/blip, Model.shift_bump, fn gear_pull. Test traces old-vs-new = the regression proof (trace_test.rs, oldcrate/newcrate in the README folder). drivesim2 section 2 is broken (harness drift), not the DLL.\n",
    r"\city-racing-world-editor.md": "\n## 2026-11-13 GUI rework (player modal: editor layout + amber)\n"
        "Top toolbar (Undo Redo Save | 9 tools with pixel-art icons | Look Routes Help Hide), right inspector 236 HUD wide (tool title amber, para() wraps tool text by PHRASES split on double spaces, then words; colours YELLOW->TEXT, WHITE->TEXT_HI, GREY->HINT), status bar (message / hovered icon name / camera keys, saved state right), F1 = help window, F2 = hide (was F1). icons.rs 11x11 '#'/'.' grids drawn as rect2 runs. panel_box is a Vec (toolbar, inspector, status, help). The game font draws an apostrophe like a double quote: avoid ' in new UI text. crworld adbf2c64 installed in the Editor copy.\n",
    r"\city-racing-stage2-extras.md": "\n## 2026-11-13 birdcam v2 + race arrow + clouds\n"
        "birdcam: bird = chase view 3 + BC_ON (every HUD part tests views 1..3; v1 used cutscene mode 4 = no HUD, spinning). Chase fn 0x004018c0: entry cave records the camera, exit 0x00401b3c replaces eye/aim (heading-up). Sliders bird_height_m 15 / bird_tilt_deg 47. Race arrow 0x0045ea60 = camera-space point (0,0.375,0.5) aimed by 0x00454df0(pos edx; target POINT, up) - bird view re-aims it in a level camera frame (BA_CAVE .crhl +0x1D200). panini: arrow height ARROW_HEIGHT 82 % at any vfov (0x0045eae2 -> PAN_ARROW .crmod +0x824), clouds Clouds.msh (0x00428590) scaled x SKY_SCALE (PAN_CLOUD_CAVE +0x940). cam+0xd4 = inverse view (rows right/up/fwd/pos), D3DXMatrixInverse at 0x00402243.\n",
}
for name, text in add.items():
    p = M + name
    s = io.open(p, encoding="utf-8").read()
    if text.strip()[:40] not in s:
        io.open(p, "w", encoding="utf-8").write(s.rstrip("\n") + "\n" + text)

mi = io.open(M + r"\MEMORY.md", encoding="utf-8").read()
mi = mi.replace("- [City Racing HANDOFF — read first](city-racing-handoff.md) — 2026-11-12 night: World Editor build DONE + installed in the Editor copy; player to tick Object roll + A* fix; NEXT = tidy RE Control Panel (alphabetical, wrong tabs, no lingering terminal); standing rules; on-hold list",
                "- [City Racing HANDOFF — read first](city-racing-handoff.md) — 2026-11-13: panel tidy, birdcam v2, arrow, clouds, realistic gearboxes, editor GUI built; NEXT = all queued + parked items except peds on bridges; log in investigations/2026-11-12-panel/README.txt")
assert "2026-11-13: panel tidy" in mi
io.open(M + r"\MEMORY.md", "w", encoding="utf-8").write(mi)

io.open(W, "a", encoding="utf-8").write("\nHANDOFF written 2026-11-13 ~05:00 (player /compact; then: all queued + parked except peds on bridges).\n")
print("handoff", len(h), "history", len(hist))
