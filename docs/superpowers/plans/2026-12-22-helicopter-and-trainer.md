# Helicopter and Trainer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fly Crimelife 3's helicopter in both towns, and open a hidden trainer menu with `` ` `` / `NUM *`.

**Architecture:** The helicopter is a `Vehicle` whose spec `flies`; `src/flight.rs` steps it instead of `CarMotion::step`, and the shared vehicle code keeps its hands off it while it is in the air. The trainer is `MenuKind::Trainer` in `src/trainer.rs`, acting on the existing resources.

**Tech Stack:** Rust 2021, Bevy 0.19, FixedUpdate at 30 steps a second.

**Spec:** `docs/superpowers/specs/2026-12-22-helicopter-and-trainer-design.md`

## Global Constraints

- Build/test: `export PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig LD_LIBRARY_PATH=/tmp/cl3-alsa/lib; cargo build --offline; cargo test --offline`, 0 warnings.
- Values from `object7457heli1`: top 17, +0.3, -0.7, reverse 0.35 to -6, turn 4, tilt 4 to 18 and back 2, friction 0.2, climb/descend 4, lift 40 steps x 3, walls below max(height, 40), dent `4 + speed/2.5` above 5, out below 2, body scale 9.2 at +20, rotor 1.5/1.5/0.8 at +36, rotor `24 + random(12)`, shadow below 40.
- No commits unless the user asks.

## Review Focus

- A helicopter in the air over people, cars, the player and lamp posts: nothing touches it (test `a_flying_helicopter_touches_nothing_below`).
- Getting out at altitude: refused (test `nobody_gets_out_in_the_air`).
- Fly mode near vehicles and the sea: no boarding in the air, no swimming (test `a_flyer_neither_swims_nor_boards`).
- Spawning next to walls and in the sea: never inside (test `spawned_vehicles_stand_free`).
- Trainer key bound to an action in the settings: does not open (test `a_bound_key_does_not_open_the_trainer`).

---

### Task 1: The helicopter flies

**Files:** Create `src/flight.rs`; modify `src/vehicles.rs`, `src/controls.rs`, `src/pad.rs`, `src/audio.rs`, `src/player.rs`, `src/npcs.rs`, `src/traffic.rs`, `src/main.rs`.

**Interfaces:**
- Produces: `VehicleSpec.flies: bool`, `vehicles::HELICOPTER`, `Vehicle.altitude: f32`, `Vehicle::airborne() -> bool` (altitude > 0), `flight::Rotor` state in `Vehicle.flight: flight::Flight { speed, lift, pitch, roll, rotor }`, `flight::fly(vehicle, keys: FlightKeys, world)`, `vehicles::HELIPADS: [(City, Vec2, f32); 2]`, `Action::Climb`, `Action::Descend`.

- [x] Tests in `flight.rs`: `getting_in_lifts_it_120` (40 steps, altitude 120, no orders taken), `it_tops_out_at_17`, `it_backs_up_to_6`, `walls_stop_it_low_and_not_high`, `it_cannot_descend_into_a_roof`, `a_hovering_helicopter_turns_on_the_spot`.
- [x] Tests in `vehicles.rs`: `nobody_gets_out_in_the_air`, `a_flying_helicopter_touches_nothing_below`, `a_landed_helicopter_sinks_in_the_sea`.
- [x] Implement; parts: body, two skids (walls of `b_background1996`), rotor; ground shadow by `vehicles::place_shadows`; `Engine::Helicopter` = `0666_helicopter_loop`; camera 240 back, 60 up, building check by height; helipads moored like the jet ski (generalise `moor_jet_ski` to `moor_vehicles`).
- [x] Run all tests: pass, 0 warnings.

### Task 2: The trainer

**Files:** Create `src/trainer.rs`; modify `src/dialog.rs`, `src/player.rs` (fly), `src/clock.rs` (`stopped`), `src/crime.rs` (`god`, `set_wanted`), `src/weapons.rs` (`arm_fully`), `src/main.rs`.

**Interfaces:**
- Consumes: `HELICOPTER`, `HELIPADS`, `spawn_vehicle`, `Action::Climb`/`Descend` from Task 1.
- Produces: `MenuKind::Trainer`, `trainer::Trainer` resource, `PlayerState::flying`, `Clock::stopped`, `Crime::god`, `Crime::set_wanted(u8)`, `WeaponState::arm_fully()`.

- [x] Tests: `a_bound_key_does_not_open_the_trainer`, `spawned_vehicles_stand_free`, `at_most_ten_spawned_vehicles`, `a_flyer_neither_swims_nor_boards`, `god_mode_takes_no_harm`, `wanted_levels_can_be_set`, `a_stopped_clock_stands_still`.
- [x] Implement the rows of the spec.
- [x] Run all tests: pass, 0 warnings.

### Task 3: In the game, and the docs

- [x] Screenshots: helicopter parked, taking off, flying over town, landing, trainer menu, fly mode.
- [x] README (controls, trainer), AGENTS.md, memory.
