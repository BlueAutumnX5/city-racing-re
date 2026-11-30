# City Racing In-Game World Editor (`crworld.dll` + `viewerpatch`)

The World Editor runs inside a dedicated copy of `game.exe` patched with `.crvw` (`viewerpatch`) and loads `crworld.dll` (`rust/crworld`).
Unlike the stock `Editor mode=1` (which spawns an empty world), it runs with `Editor mode=0` and `Game menu=0` so the **living city** (traffic, pedestrians, AI, sun/time phase, physics) is active while you fly and edit.

## Controls & Camera
- **WASD / E / Q**: Free-fly camera movement (`Shift` boosts speed)
- **Right-click hold** or **M**: Toggle mouse look (uses Windows Raw Input for 1:1 rotation without cursor-warp loss)
- **Hold T**: Advance time of day (sky/sun phase)
- **H**: Toggle developer stats overlay
- **Insert**: Toggle AI route overlay
- **Ctrl+Z / Ctrl+Y**: Unified undo/redo across routes, road/sidewalk meshes, terrain, objects, bridges, and ground textures
- **Ctrl+S**: Save edits directly to `Data/World.pak`, `Data/Objects.pak`, `Data/Textures.pak`, and `crsurface.dat` (keeping session backups in `Edits/`)

## Tools
1. **Tool 1 — Road & AI Line** (`roadtool.rs`, `roadmesh.rs`, `junction.rs`):
   - Modes (`R`): AI line (dirt), AI line (city), Match road surface, Asphalt road, Dirt road
   - Width (`,` / `.`), fine lane offset (`[` / `]`), separate road-only mode (`L`), solid water slab (`O`), gentle bed smoothing (`G`), auto-join toggle (`J`), repair roads (`F`)
   - Preserves road/sidewalk geometry, writes `GlobalRoute.dat` lane/material byte (`+0x22`), clears grass under new roads, and handles T/L junction merging and fading.
2. **Tool 2 — Walkway & Sidewalk** (`roadmesh.rs`):
   - Modes (`R`): Sidewalk mesh + kerb + fade strips, or AI pedestrian line only (`kind 4`)
3. **Tool 3 — Eraser** (`roadtool.rs`, `junction.rs`):
   - Modes (`R`): AI lines only, or lines + road/sectoring/sidewalk meshes
4. **Tool 4 — Buildings & Objects + 3D Gizmo** (`objtool.rs`, `objfile.rs`, `gizmo.rs`):
   - Pick, move, copy (`C`), delete (`Del`), place from catalog (`N`, `[` / `]`), cycle overlapping objects (`Tab`)
   - 3D Gizmo modes: Translate (`G`), Rotate (`R`), Scale (`B`), World/Local axes (`L`), Snap (`P`)
   - `Z` / `X` yaw, `PgUp` / `PgDn` elevation, `Home` snap to ground/water, `F` fence-along-line (`GTYPE_BUILDING`), `I` import Wavefront `.obj` from `Import/`, and `Object up direction:` roll support (`objup`)
   - Non-uniform scaled models automatically generate `Data/Static/Custom/...` `.msh` variants with collision slots preserved
5. **Tool 5 — Ground & Road Paint / Surfaces** (`texpaint.rs`):
   - Live painting on `LandscapeTex.jpg` (ground texture) and `RoadsAlpha.jpg` (asphalt/dirt blend mask) with mipmap updates
   - 10 surface types with per-cell grip multipliers saved to `crsurface.dat` (`CRSF` format, read at runtime by `surfaces` exe hook)
6. **Tool 6 — Bridges** (`bridgetool.rs`, `bridge.rs`):
   - Click two bank points to place single or chained bridge spans (`C` toggles single/chain)
   - Automatically levels sagged decks above water, cuts hills protruding through decks, and builds custom stretched `.msh` files (`Data/Static/Bridges/Custom/`) with full Bullet collision (`slot 12`)
7. **Tool 7 — Grass, Trees & Stones** (`grasstool.rs`):
   - Live editing of `StaticObjectsPlaceMap.dat` with per-part plant count guards and live sector replanting (`plantseed` preserves tree/rock appearance per cell)
8. **Tool 8 — Terrain Sculpting** (`terraintool.rs`, `terrain.rs`):
   - 11 brush shapes: Raise, Lower, Smooth, Flatten, Set Height, Cliff, Terrace, Roughen, Erode, Line Ramp, Curve Path
   - Soft / Linear / Hard falloff (`V`), road/bridge protection guard (`4 m` buffer + `8 m` blend), and automatic following for AI lines, objects, and plants
9. **Tool 9 — Fill Gaps & Route Repair** (`pathtool.rs`, `grid.rs`):
   - Inspects and fixes route-network gaps, level transitions, and shipped pavement restoration (`F` / `R`), enforcing the engine's `<= 4` links per cell and border guards

## Syncing Edits to the Playable Install (`worldlayer`)
`worldlayer` bridges the World Editor copy and the playable `City Racing RE` install via `mods/World edits/`:
- **Objects**: Changed `StaticObjects.obj` lists, custom bridges (`bridge__*`), and scaled meshes (`custom__*`) live as an overlay layer so `carmod` / `cartuner` rebuilds never erase map edits.
- **Routes**: Diffed against `routes-applied.bin` (or `WorldEdits_GlobalRoute.patch.json`) so Map Editor changes are preserved.
- **World / Textures / Surfaces**: Modified `.msh` files, `AltitudeMap.dat`, `StaticObjectsPlaceMap.dat`, `LandscapeTex.jpg`, `RoadsAlpha.jpg`, and `crsurface.dat` are packed cleanly into `World.pak` / `Textures.pak` and copied alongside `game.exe`.
