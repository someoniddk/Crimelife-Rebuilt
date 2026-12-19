# Devit sandbox, pause exit, bike crash — implementation plan

> For agentic workers: executed natively in this session (user said "yes do it").

**Goal:** the design in `docs/superpowers/specs/2026-12-15-devit-sandbox-design.md`.
**Architecture:** Crimelife 2 rooms are converted by the Python tools into the same
`assets/interiors/<name>.tsv/.png` format Crimelife 3's rooms use; `interiors.rs`
gets per-city doors. Jobs take per-city data. The bike crash is a player state.
**Tech:** Rust, Bevy 0.19, `cargo test --offline`; Python 3 tools run with `-I`.

## Global constraints
- Source-faithful; no hand-made invisible walls; generated assets only via tools.
- Seaside City behaviour unchanged except the bike crash and the menu button.
- Saves stay readable both ways (old saves load; new fields optional).
- Build/test: `PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig cargo test --offline`.

## Review focus
1. Leaving to the main menu while driving / dead / indoors / in a job → the new
   process starts clean at the main menu; the old one exits only if spawn worked.
2. Bike crash next to a wall with a wall behind it → rider never ends inside a solid.
3. Bike crash while wanted, in a race, or a taxi job → job fails as when leaving
   the vehicle; no stuck "driving" state.
4. Entering a Devit door while wanted / in a vehicle → same rules as Seaside doors.
5. Bowling with < $50 → "Not enough money.", no charge.

### Task 1: Pause menu → main menu
Files: `src/menu.rs`. `Ask::Leave`; Pause page: RESUME 160, MAIN MENU 208,
SETTINGS 256, CREDITS 304, QUIT 352. Yes → `restart_to_menu()` spawns
`current_exe()` with `CL3_MAIN_MENU=1` and the same args, then `AppExit`;
on spawn error shows the error as the page note. `MainMenu::default` opens
`Page::Main` when `CL3_MAIN_MENU` is set.
Test: `leaving_asks_first_and_then_restarts` (Ask→No keeps pause; Ask→Yes sets
`menu.restart`).

### Task 2: Bowling alley turned the right way
Files: `tools/crimelife2/make_devit.py`. Only an arrow overrides the direction an
object's create event set. Regenerate `assets/devit/`. List every object whose
create event sets `direction`/`rotz` and check each in a screenshot.
Test: existing devit tests; `places.tsv` solids of bowlbuild match its turned mask.

### Task 3: Bike crash
Files: `src/vehicles.rs`, `src/player.rs`.
- `vehicles.rs`: speed before `advance`; player bike (`spec.ride.is_some()`)
  with speed > 7 that hits a wall or a car → `Thrown { from, way, speed, wall }`
  message; driver becomes Nobody, bike speed 0; armour/health −(4+speed);
  Sfx wall 240 / car 251 (map to existing Sfx).
- `player.rs`: `PlayerState::throw(...)`: flies 2 steps... over the obstacle to
  the first free spot within 60 px ahead, else `way_out`; lies 30 steps
  (`fall_dead` pose), then stands; no control meanwhile.
Tests: `a_fast_bike_throws_its_rider_over_the_wall`, `a_slow_bike_does_not`,
`the_rider_never_lands_inside_a_wall`.

### Task 4: Crimelife 2 rooms converted
Files: `tools/crimelife2/make_rooms.py` (new). Rooms 360 SafeHouse1, 375
SafeHouse2, 374 MuseumIN, 388 bowinglIN, 387 bowling lane → `assets/interiors/
cl2_<number>.tsv` (+ `.png` height plan, + `cl2_<number>.places` for start,
exit, wardrobe, save, bowling spots, people). Texture names `cl2_*`.

### Task 5: Devit doors and rooms
Files: `src/interiors.rs`, `src/devit.rs`, `src/main.rs`. Rooms get a file name;
Devit doors at the CL2 enter markers (home, wardrobe house, museum, bowling).
`use_doors`/`use_rooms` run in both towns; Seaside-only rooms stay Seaside.
Home: save spot inside; wardrobe house: wardrobe inside (replaces `visit_homes`).
Test: `every_devit_door_leads_to_a_free_spot_and_back`.

### Task 6: Bowling
Files: `src/bowling.rs` (new). Marker in the alley: "PLAY BOWLING FOR $50?";
lane: ball swings along the line, Space releases the arrow, Space throws;
pins as in `korina`; >7 pins "STRIKE! YOU WON 100$", =7 "SPARE! YOU WON 40$";
"PLAY AGAIN?". Tests: pin counting and payouts, no money no game.

### Task 7: Devit side jobs
Files: `src/jobs.rs`, `src/progress.rs`, `src/devit.rs`, `src/achievements.rs`?
(no new achievements). Per-city: race marker + 5 races, addresses, garage +
own list of Devit vehicles; `Progress::devit_races`, `devit_thefts` saved.
Ambulance job: like the taxi, patient → hospital door, time limit, level pay.
Parked taxi, fire truck at sensible Devit spots.
Tests: the Seaside job tests run for Devit data too.

### Task 8: Docs and full check
README, AGENTS.md, memory; full test; real-game check of each part.
