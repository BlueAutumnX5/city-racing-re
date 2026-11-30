# Project Advances & 100% Rust Architecture

## Engine & Gameplay Additions (November 2026)

### `crdrive.dll` (32-bit `no_std` Rust DLL)
- **Drivetrain & Gearboxes** (`drive.rs`, `model.rs`): Per-car manual, automatic (`P/R/N/D/2/1`), and F1-paddle gearboxes, realistic gearing, flywheel momentum, over-rev engine blow-up, Alpha rotary redline buzzer (`buzz.rs`), hill-assist removal, and dead-AI engine wind-down.
- **Smart Traffic & Racers** (`traffic.rs`, `racer.rs`, `hairpin.rs`):
  - Multi-rule traffic intelligence (jam resolution A–H: nose-to-nose keep-right, knot backing, wedged escape loops, 25 km/h wreck bypass, dead-queue passing, U-turn/3-point turnarounds, heading-predictive calmer dodges).
  - Aware racers (`smartracers` modes) and hairpin cornering (`hairpins`) that trim lookahead aim and brake realistically into tight switchbacks.
- **Police Chase AI** (`police.rs`): Configurable chase targets (`You`, `Racers`, `Traffic` mask), ghost-cop stale-target fix, and per-car police sirens (`sirens.rs`, real DirectSound 3D looping voices).
- **Acoustics & Horns** (`echo.rs`, `walls.rs`, `reverb.rs`, `horn.rs`): Background worker-thread raytraced wall/terrain early reflections, building muffling, stereo reverb bus, and per-car synthesized/PCM horns.
- **Physics & Environment** (`water.rs`, `raygrid.rs`, `lamps.rs`, `hud.rs`, `recorder.rs`):
  - Buoyancy, drag, and hydrolock (`water`, `hydrolock`)
  - Spatial grid ray acceleration (`fastrays` / `raygrid.rs`)
  - Turn signals, reverse lights, air-wheel spin, shift-light bar (`shiftbar.bgra`)
  - Debug Play Recorder (`recorder`, `F9` bookmark, `Play logs/*.log`, HUD status line `rechud`)

### `game.exe` Binary Modding (`cr-patcher` / `racemod`)
- **Rendering & Camera**: Panini wide-FOV projection (`panini`, hard vertical squeeze + edge blend + supersampling), per-pixel reflector headlights (`headlights`, `hlcars`, `darknight`, `nightlock`), bird's-eye camera (`birdcam`), HUD hide key (`G`), working shadows, Milky Way skybox (`milkyway`), render/physics distance sliders (`viewdist`, `physstatic`, `physcars`, `physlamps`), and `carlimit` up to 256 cars.
- **World & Editor Hooks**: `tallland` (raises Bullet heightfield collision ceiling from 81 m to 241 m), `keeplinks` & `linkpath` (preserves non-adjacent route links + level-aware A*), `objup` (roll axis in `StaticObjects.obj`), `natureobj` & `plantseed` (editable rocks/trees with deterministic per-cell appearance), and `surfaces` (`crsurface.dat` per-cell tyre grip).

## 100% Rust Workspace (`Cargo.toml`)
All tools, patchers, asset pipelines, GUIs, live diagnostics, and validators have been unified into a Rust workspace:

| Crate | Purpose |
|---|---|
| `cr-core` | Paths (`crpaths`), `.hdr/.pak` archives (`crpak`), `.msh`<->`.obj` (`assets`), car tuning (`cars`/`carmod`), DDS mipmaps (`ddsmip`, `dial_faces`, `skyprep`, `shiftbar_paint`), audio (`mp3wav`, `newaudio`), `worldlayer`, `corrupt`, `exepatch`, `trafficmod`, `crsetup`, log readers (`playlog`, `drivelog_report`) |
| `cr-asm` | Pure-Rust Intel-syntax x86-32 assembler & disassembler over `iced-x86` (`BlockEncoder`) |
| `cr-patcher` | Pure-Rust `racemod`, `headlights`, `panini`, and `viewerpatch` (`game.exe` & Editor `game.exe` patchers) |
| `cr-cli` | Unified CLI (`city-racing <tool> ...`) + standalone binaries for every script |
| `cr-gui` | **Macroquad + egui-macroquad** desktop apps: `cr-panel` (RE Control Panel), `cr-tuner` (Car Tuner), `cr-mapeditor` (600×600 Route & Density Editor), `night-headlights` (Live Night/Headlight sliders), `cr-visualizer` (Maps & Dyno Curves) |
| `cr-live` | Windows live-memory tools (`realtime`, `livewatch`, `livepatch`, `fadewatch`, `carsnap`, `cpuprofile`, `stutter`, `drivelog`, etc.) |
| `cr-sim` | Unicorn x86 emulator + `iced-x86` validator suite (`checkall`, `racesim`, `drivesim2`, `s2check`, etc.) |
| `crdrive` | 32-bit `no_std` drivetrain/AI/audio DLL (`bin/crdrive.dll`) |
| `crworld` | 32-bit in-game World Editor DLL (`bin/crworld.dll`) |
| `crlaunch` | Windowless Windows GUI launchers (`RE Control Panel.exe`, `World Editor.exe`) |
| `*test` | 32-bit Windows hardware/DirectSound/D3D9 test harnesses (`airwheeltest`, `deadenginetest`, `dsduptest`, `echotest`, `rectest`, `shiftbartest`, `sirentest`) |
