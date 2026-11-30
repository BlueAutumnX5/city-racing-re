import io
M = r"C:\Users\USER\.claude\projects\C--Program-Files--x86--GameTop-com-City-Racing-RE\memory"
h = io.open(M + r"\city-racing-handoff.md", encoding="utf-8").read()
start = h.index("## CURRENT (2026-11-12)")
end = h.index("## STANDING RULES")
old = h[start:end]

hist = io.open(M + r"\city-racing-handoff-history.md", encoding="utf-8").read()
mark = "Newest first. Facts here may be superseded; topic memories hold the living details.\n"
assert mark in hist
hist = hist.replace(mark, mark + "\n" + old.replace("## CURRENT (2026-11-12)", "## STATE 2026-11-12 (build day, superseded by the handoff's CURRENT)") + "\n", 1)
io.open(M + r"\city-racing-handoff-history.md", "w", encoding="utf-8").write(hist)

new = """## CURRENT (2026-11-12 ~22:00, before the player's /compact)
**Installed (re-hash before claiming anything):**
- RE game.exe 18D2B8BDE45B0F80 = player's Apply 2026-11-12 14:57: keeplinks + tallland + linkpath (+ all older extras). `echoes` absent from the 11-10 Apply list: ask whether they unticked it. RE world = their Apply 2026-11-09 22:34.
- Editor copy D:\\Projects Overflow\\City Racing Editor: game.exe DADBC6A6C93517E1 (tallland K 6 + linkpath + objup + keeplinks), crworld.dll D814A83CB71447ED. Backup of the pre-build pair: D:\\Projects Overflow\\City Racing Work\\backups\\editor-exe-2026-11-12_204341. It holds the player's REAL work: never restore it, test on scratch copies (EditorTest, deleted after).
- crworld 149 tests pass. Source backup before the build: backups\\pre-build-2026-11-12.

**PLAYER STILL TO DO (tell them):** RE Control Panel: tick "Object roll", race choice "Stock routes + A* fix" -> Apply (dry build 9F3B6B3FAE571891). Restart World Editor.bat for the new DLL. Then test: drive off a NEW bridge (ends now = highest ground across the deck width, at the end and 4 m past, + 0.2 m), junctions, Fill gaps, Fix junctions, gizmo, twist.

**NEXT JOB after /compact (player asked 2026-11-12):** TIDY THE RE CONTROL PANEL (crpanel.py): (1) rows alphabetical within each tab (player: "not alphabetically correct"), (2) move rows that sit on the wrong tab (look at every row: e.g. World-Editor-related extras keeplinks / linkpath / tallland / objup are on Gameplay; decide a logical home, ASK with the options modal if unsure since it changes what they see), (3) "I hate when I have to manually close a terminal after I open control panel": RE Control Panel.bat leaves a console window open -> launch with pythonw / `start "" pythonw crpanel.py` and exit the .bat, or a Rust launcher (CLAUDE.md: apps in Rust). Check the other .bat launchers (World Editor.bat, Stutter Profiler.bat) for the same. After crpanel edits: py_compile, build crpanel.Panel() off-screen (panelcheck_nov12.py exists), dry setup with a scratch json copy. Never change the player's saved settings.

**What the 11-12 build did (full detail: [[city-racing-world-editor]] section 2026-11-12, investigations\\2026-11-11 + 2026-11-12-build in the work folder):**
- Cliff fall fixed (tallland: Bullet heightfield ceiling 81 -> 241 m, GetExactAltitude ray 160 -> 480 m, its endless MessageBox removed); editor clamps terrain with "Height limit reached".
- Tool 9 spawns + races: linkpath (A* follows saved links, ignores boxes > 10 m on another level); tool 9 Fill gaps F, R surface, restore-shipped-cells-under-bridges button; level-aware lines/picking/erase (LEVEL_M 10).
- Terrain under every road; roads/paint/sidewalks/AI cells follow (sidewalks seated where land bulges). Junctions like stock city (paint cut both roads, splice, Fix junctions F in tool 1, tool 3 "Lane paint only"). Bridges: chain of pieces to 1200 m (C = one piece to 840 m), ends lifted. Gizmo (G R B, L, P, wheel, 9 fields, twist, roll via objup, scale = saved copies in Data/Static/Custom/).
- Live-QA bugs fixed: glyph-less chars crashed the game's text draw; N placed a Custom slab; the game's Debug-out F/G keys (flat shading = "jagged road") are now swallowed by the editor.
- Not live-tested: junction pass, Fill gaps, restore-under, bridge landing feel, roll in the RE game (needs Object roll Apply).
- ON HOLD (player): race billboards near bridges ("Measure to the deck" chosen, do later).

"""
h = h[:start] + new + h[end:]
h = h.replace('description: "READ FIRST: 2026-11-12 - World Editor build running (wf_d31048bc-5c4: tallland/linkpath/objup exe extras + Rust grid/terrain/junction/bridge/gizmo); installed game.exe 4DEBF6D3 (keeplinks on); world applied 11-09; old blocks archived in city-racing-handoff-history"',
              'description: "READ FIRST: 2026-11-12 night - World Editor build DONE + installed in the Editor copy (DLL D814A83C, exe DADBC6A6); RE game 18D2B8BD (tallland+linkpath); player to tick Object roll + A* fix; NEXT JOB = tidy RE Control Panel (alphabetical, wrong tabs, no lingering terminal)"')
io.open(M + r"\city-racing-handoff.md", "w", encoding="utf-8").write(h)
print("handoff", len(h), "history", len(hist))
