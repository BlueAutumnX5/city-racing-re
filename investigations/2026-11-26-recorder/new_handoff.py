r"""new_handoff.py - replace the handoff's header + CURRENT block (the old block is already in the history file) and
add the 11-26 standing rules / on-hold items. 2026-11-26 (player: "prepare for /compact")."""
p = r"C:\Users\USER\.claude\projects\C--Program-Files--x86--GameTop-com-City-Racing-RE\memory\city-racing-handoff.md"
s = open(p, encoding="utf-8").read()
a, b = s.index("---\nname:"), s.index("## STANDING RULES")
HEAD = r'''---
name: city-racing-handoff
description: "READ FIRST: 2026-11-26 night - installed game.exe d2749d65 + crdrive 8A84DC0B (ghost-cop fix + DEBUG RECORDER on); REA 6.10.1/Ghidra 12.2 live; >160-car crash = old screech bug (fixed 11-16); NEXT: player's choice (car limit test, divide-by-zero dump, on-screen line)"
metadata:
  node_type: memory
  type: project
  originSessionId: 58616271-b9db-45c9-ae0d-d78c465851e1
---

Kept SHORT on purpose (player 2026-11-12: "the handoff is overloaded with old things ... clean it"). Old state blocks live in [[city-racing-handoff-history]] (the 11-22 block moved there 11-26). Details of every system live in the topic memories (MEMORY.md index). Replace the CURRENT block when state changes; move a superseded block to the history file instead of stacking here.

## CURRENT (2026-11-26 ~23:30, the player asked to prepare for /compact)
**Installed now (RE, player Applied 22:57 + restarted the Claude app):** game.exe d2749d6507012c7c (= saved settings incl. `recorder` ON; the dry build matched byte for byte), crdrive.dll 8A84DC0B720691CF = ghost-cop fix + debug recorder (+ everything of 1CFC965A). Apply path holds the same (nothing waiting). Backups: investigations\2026-11-26-recorder\crdrive_apply_before_recorder_4603e7c3.dll (ghost fix only), investigations\2026-11-22-police\crdrive_apply_before_ghostfix_1cfc965a.dll.
**Player settings now (their 11-26 01:44 Apply):** police chase mask 2 = Racers only ("You" OFF, their choice: lightbar = display only -> with the fix it stays dark, nobody chases you), fixedstep 144 Hz, police_max 12, traffic_cars 100, car_limit 160, policedmg OFF.
**World Editor:** owned by the player's SEPARATE session (11-22 afternoon, did "2b": road bed, dirt joins, restore brush; crworld 7DA74681 installed). Its next item: the Editor crash fix (investigations\2026-11-26-editor-crash\README.txt, stale hover_plant). Do NOT edit crworld from this session.

Done 11-26 (details in the topic memories):
- OC folders = OpenCode clones, reviewed: research only, real trees untouched ([[city-racing-oc-folders]]).
- GHOST COPS fixed ([[city-racing-police-chase-ai]]): stuck/wrecked cops kept a remembered chase (+0x1e78 = 4) -> lightbar on after a bump, cops turning on the player, no arrest. policecheck 23/23 (old DLL 18/23).
- DEBUG RECORDER built + applied + ticked ([[city-racing-play-recorder]]): Play logs\*.log, F9 = MARK, reader re-tools\playlog.py, recordercheck 11/11 on real Windows (rust\rectest). On-screen line NOT built (needs a modal).
- REA 6.10.1 + Ghidra 12.2 + Oracle GraalVM 25 + portable Node 26.13.1 installed, both configs, skill 63; the player restarted the app ([[reference-rea-ghidra]]).
- ">160 cars crashes" = the 11-14 crashes at 168 cars were the screech-echo freed-car bug (crdrive +0xa7c0, dumps 208/13636), fixed 11-16 by car_alive(); no per-car table caps at 160 (all 256). investigations\2026-11-26-carlimit-crash\README.txt. Told the player; a test above 160 (e.g. 200) with the recorder on is THEIR choice.

**NEXT (ask the player):** (a) car limit test above 160 with the recorder on, then read the log (playlog.py); (b) the OPEN 11-22 00:33 game.exe INTEGER DIVIDE BY ZERO at 0x0043e0f7 (AI code, dump game.exe.21228.dmp) - first real job for REA 6.10.1 (mcp__rea__* after the restart; check mcp__rea__binary_session says 6.10.1); (c) the recorder's on-screen line (alarm + modal with previews); (d) items ON HOLD below.

'''
s = HEAD + s[b:]
rules_anchor = "- Usage limits stop background workflows mid-run: record run ids here, check partial edits (diff vs the pre-build backup) before resuming.\n"
assert s.count(rules_anchor) == 1
s = s.replace(rules_anchor, rules_anchor + r'''- crdrive links NO C runtime: no core float formatting ({:.1} -> __aulldiv) and no big stack temporaries (__chkstk): use recorder::F / P (11-26).
- A pointer kept across frames (cars, plants, objects) must be re-checked against the game's live list before every read: ghost cops, the Editor crash and the screech crash were all this (11-26).
- Read a player's report against THEIR current settings first (the "You" box was off) - racemod_state.json + crpanel.log timeline.
- Other AIs (OpenCode) work in "... OC" clones: review + gate + ask before merging anything ([[city-racing-oc-folders]]).
''')
hold_anchor = "## ON HOLD (player said \"later\"; keep remembering)\n"
assert s.count(hold_anchor) == 1
s = s.replace(hold_anchor, hold_anchor + "- Debug recorder: the ON-SCREEN line (+132 reserved; shows in YouTube recordings: modal first); maybe log rotation.\n- Unrelated test: traffic_tests::decide_is_cheap fails on timing today (95 us > 60, debug build; traffic code unchanged) - re-check on a cool PC.\n- Windows user env JAVA_HOME / GHIDRA_INSTALL_DIR point at older copies on C: (offered to repoint; not asked yet).\n", 1)
s = s.replace("- DEBUG RECORDER (player's idea 11-22, spec + choices saved): [[city-racing-play-recorder]] - parked for the usage limit, \"we still work for that in the future\".\n", "")
open(p, "w", encoding="utf-8").write(s)
print("handoff written:", len(s), "chars")
