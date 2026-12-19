# AGENTS.md — Crimelife 3 Rust revival

## What this project is

Crimelife 3 is an open-world GameMaker 8-era crime sandbox: a GTA-style city with driving, shooting, pedestrians, police/wanted levels, missions, vehicles, weapons, and a large hand-built map. It is trapped in old GameMaker/Direct3D-era technology, so this project revives it as a native Rust + Bevy application.

This is a **source-faithful port/remaster, not a remake**. Preserve the original map, vehicles, pedestrians, weapons, missions, animations, sounds, spawn logic, handling, and visual style. Modernize the platform layer (windowing, rendering, input, audio), not the game design. When the Rust code and the original game disagree, the original wins.

The north star is a playable, clean, faithful version of Crimelife 3 that looks and behaves like the original, without the old engine's limitations.

## Repository layout

- Project root: `/home/alexpoole/AI/Crimelife 3 project`
- Git repository: `/home/alexpoole/AI/Crimelife 3 project/crimelife3-rust` (the parent directory is **not** the repo)
- Original game and reference tools live beside the Rust project:
  - `Crimelife-3_classic (original)/Crimelife3.exe`
  - `OpenGMK-master/` (dump/rawdump tooling)
  - reference screenshots and videos in the project root
- Extracted/decompiled reference data is often under `/tmp/opencode/clref2`; treat it as cache and regenerate it when needed.

Rust modules:

- `src/main.rs` — app setup, startup order, update-system order, screenshot/quit helpers.
- `src/modelfmt.rs` — `.mod` loading, GameMaker→Bevy coordinate conversion, shared mesh builders.
- `src/world.rs` — room 399 reconstruction, map chunks, collision masks, sea/sky.
- `src/player.rs` — player rig, camera, movement, animation.
- `src/npcs.rs` — `pedman1` pedestrian rig, sidewalk movement, pedestrian animation, mission NPC.
- `src/vehicles.rs` — vehicle specs/meshes, drivable cars, HUD/minimap, traffic (active rewrite area).
- `src/weapons.rs` — pickups, held weapons, firing, weapon models.
- `src/missions.rs` — story mission state and markers.
- `src/audio.rs` — extracted sounds, engine loops, door/horn/collision effects.

- `src/heroes.rs` — Eric and Franky: looks, clothes, and the names swapped in mission texts.
- `src/cities.rs` — Seaside City and Devit City: bounds, hospital doors, `in_seaside` run condition.
- `src/devit.rs` — Devit City (Crimelife 2's room `City1`), placed at x = -40000; map, collision, parked cars (plus a taxi and a fire engine for the side jobs), guns, doors. It is the sandbox: no story missions; shops are still missing.
- `src/buildings.rs` — Devit's interiors (home `SafeHouse1`, `SafeHouse2`, `MuseumIN`, `bowinglIN`), as rooms past `interiors::DEVIT_ROOMS`; doors, saving by the bed, the wardrobe.
- `src/bowling.rs` — the bowling game of Crimelife 2's room 387 ($50; 8+ pins pay $100, 7 pay $40).
- `src/jobs.rs` — side jobs with per-town data (`Work`: races, addresses, garage, hospital); Devit adds the ambulance job. A save is in one town, so `races`/`thefts` count for that town.
- Bike crash: `vehicles::Spill` (sent by `move_vehicles` and `npcs::run_over`), `vehicles::spill_rider`, and the tumble in `player.rs`.
- `src/menu.rs` — the pause menu's MAIN MENU starts the game again with `CL3_MAIN_MENU=1`, which opens the main menu instead of the splash.

Crimelife 2's assets (`assets/devit/`, `cl2_*`, `fk_*`, `devit_*`) are generated; change `tools/crimelife2/make_devit.py`, `make_rooms.py` (interiors, pins, ball, arrow) and `make_franky.py`, not the files.

Assets are in `assets/`: `room399.tsv`, `world_defs.tsv`, `collisions.tsv`, `models/*.mod`, `textures/`, `audio/`.

## Build and run

Use the project script; it creates an ALSA pkg-config shim required by `alsa-sys` and then runs offline:

```bash
cd "/home/alexpoole/AI/Crimelife 3 project/crimelife3-rust"
./scripts/run_game.sh
```

The script creates `/tmp/cl3-alsa`. After that shim exists, use:

```bash
PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig cargo check --offline
PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig cargo build --offline
```

If `alsa-sys` fails with "Package alsa was not found", run `./scripts/run_game.sh` once to recreate the shim. Do not switch to network builds; this project is built offline.

Deterministic screenshot run (after building):

```bash
DISPLAY=:0 WINIT_UNIX_BACKEND=x11 \
  LD_LIBRARY_PATH=/tmp/cl3-alsa/lib \
  CL3_FREEZE=1 CL3_SHOT=/tmp/opencode/shot.png \
  ./target/debug/crimelife3
```

Useful debug env vars:

- `CL3_FREEZE=1` — disables player input, pedestrian motion, pickup spin, and mission-marker animation for repeatable screenshots.
- `CL3_SHOT=/path.png` — saves a screenshot automatically at frame 180.
- `CL3_DIR=<degrees>` — overrides the player's initial facing.
- `CL3_HERO=Franky`, `CL3_CITY="Devit City"` — who and where, for runs without the menu.

There is no automated test suite. The practical verification loop is: `cargo check` → deterministic screenshot run → compare against original screenshots/reference frames. F12 also saves a screenshot.

## Coordinate, scale, and timing conventions

These are easy to get subtly wrong:

- GameMaker world: `+x` east, `+y` south, `+z` up.
- Bevy world: `+x` east, `+y` up, `+z` south.
- Conversion: `gm_to_bevy([x, y, z]) = Vec3(x, z, y)`.
- GameMaker direction: `0` = east (`+x`), `90` = north (`-y`), `180` = west, `270` = south (`+y`); `physics::direction_vector` gives `(cos, -sin)`. Spawn headings, race starts and parked cars all use this.
- Bevy yaw used by this project: forward is `(cos, -sin)`, so a GM direction maps to Bevy yaw `-direction` (or `360 - direction`). Do not pass a raw GM direction into `Quat::from_rotation_y`.
- Original room runs at **30 steps/second**. Convert GM pixels/step to Bevy units/second with `×30`, and per-step accelerations with `×900` when integrating by delta time.
- GameMaker transform stacks are cumulative: the last `d3d_transform_add_*` is outermost. Model draw offsets are innermost and are multiplied by the model scale.
- `.mod` UVs are already in the expected orientation; **do not V-flip them**. Textures use nearest filtering and are usually unlit with backface culling disabled.
- Vehicle wheel anchor offsets are defined in a frame rotated by GM `lDirection + 90`, not by the body yaw. This is a common source of wheels sitting outside the car.

## Original game is the source of truth

Before changing gameplay behavior, inspect the original object/script logic:

```bash
cd "/home/alexpoole/AI/Crimelife 3 project"

# Regenerate readable decompiled object/script/room text
./OpenGMK-master/target/release/dump \
  "Crimelife-3_classic (original)/Crimelife3.exe" /tmp/opencode/clref2

# Inspect one raw event exactly as GameMaker stored it
./OpenGMK-master/target/release/rawdump \
  "Crimelife-3_classic (original)/Crimelife3.exe" <object_id> <event> <subevent>
```

Event numbers that are usually needed:

- `0 0` — Create
- `3 0` — Step
- `3 1` / `3 2` — Begin Step / End Step
- `4 <id>` — collision with object `<id>`
- `7 7` — animation end
- `8 0` — Draw

The decompiled text sometimes inlines the body of a custom DnD/code action. The real arguments are in the raw `PARAMS` line. Do not infer conditions from the inlined body alone; use `rawdump`.

Important collision object IDs:

- `2` = `cam_par` (player)
- `14` = `col_par` (solid map geometry)
- `25` = `stoped_car_par` (parked/stopped cars)
- `2845` = `ped_car_par` (moving traffic cars)
- Room 399 is the city room used by the reconstruction.

## High-value gameplay gotchas

### Map and collision

- Collision is authored as 256×256 masks per map piece, scaled to 1152-unit collision tiles, with the mask spawned at `(piece.x - 576, piece.y - 576)`.
- Never add hand-made invisible walls. If movement is blocked, fix the mask/chunk alignment or the collision query, not the player path.
- Collision masks use a keyed green floor color plus darker green anti-aliased edges to mean "free"; near-black building pixels are solid.
- `room399.tsv` contains object positions only. Model names, scales, rotations, and draw order live in `world_defs.tsv`; collision GIF names live in `collisions.tsv`.

### Vehicles and traffic

- Ambient traffic has two distinct classes:
  - parked/scenery cars from generators `7458`–`7461` (parent `25`)
  - moving traffic from markers `2844`, `2846`, `2847`, `2848`, which spawn helpers `7215`/`7216` that then create a car from the wanted-level roster (parent `2845`)
- Do not use `scrCarStep` for ambient traffic. That is player-car physics, not the traffic controller.
- Follow the original per-object spawn timers, player-distance gates, occupancy checks, headings, speed limits, stop timers, and despawn rules. Ambient cars and player cars are not interchangeable behaviorally.
- A vehicle being driven by the player must be excluded from traffic AI; traffic movement must not fight `vehicle_control`.
- Fixed room vehicles, the starter Mustang, mission vehicles, tank, and stolen/entered cars must keep working when traffic is changed.

### Pedestrians

- Pedestrians use a hierarchical `pedman1` rig. Limbs must stay connected and follow the original decompiled joint behavior; do not render free-floating limb meshes.
- Pedestrian animation state lives on the root and is exported to limbs through `PedFrames`, so limb rendering stays separate from movement.
- Pedestrians should walk on sidewalks where the original does. Do not replace this with arbitrary wander AI.

### Rendering and assets

- Original extracted textures/models/sounds are the visual and audio source of truth.
- Use original sprite origins and transforms. Do not "clean up" proportions, wheel positions, camera offsets, or animation poses to look more modern.
- Keep rendering unlit/nearest-filtered and visually close to the old look unless the original itself requires otherwise.

## Current plan / priorities

1. Finish the exact traffic/vehicle rewrite: marker and generator spawners, parked vs moving behavior, headings, collisions, stop timers, 900-unit despawn, stolen-car handling, and wheel placement.
2. Finish held-weapon and full-body targeting transforms so guns sit and animate like the original.
3. Validate and correct the pedestrian rig, sidewalk paths, and animation against the decompiled `pedman1` behavior.
4. Re-audit map chunk collision/rotation, especially chunks whose visual mesh and mask disagree.
5. Complete mission/weapon/audio/HUD parity and run an end-to-end playthrough against reference screenshots and video.

A change is not "done" just because it compiles. It is done when the deterministic screenshot and behavior match the original reference.

## Working rules

- Prefer evidence from the original executable/decompilation over intuition or generic game-dev patterns.
- Keep fidelity fixes small and verifiable; avoid broad rewrites that make it hard to compare against the original.
- Preserve existing working systems while changing one subsystem at a time.
- Keep `target/` untracked (already in `.gitignore`).
- The original Crimelife 3 assets are copyrighted. This is a local fan preservation/remaster effort; do not publish extracted assets without permission.
