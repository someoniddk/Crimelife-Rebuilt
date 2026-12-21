# Seaside Water Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Swimming, sinking cars, the jet ski and moving water in Seaside City, as in Crimelife 3.

**Architecture:** `world.rs` learns where the sea is from the coast pieces' own masks; `player.rs` gets a swimming state; `vehicles.rs` gets sinking and a floating jet ski; a new `water.rs` draws ripples, splashes, the wake and the moving sea.

**Tech Stack:** Rust 2021, Bevy 0.19.

**Spec:** `docs/superpowers/specs/2026-12-21-seaside-water-design.md`

## Global Constraints

- Room units, 30 steps a second; every number from the spec as written.
- Torina City and indoors never have water.
- People on foot and the police stay out of the sea.
- No new warnings; all tests pass.

## Review Focus

- A swimmer at the shoreline must not flicker between walking and swimming.
- Leaving the jet ski next to a wall must still find a place.
- A car sinking with the player must never leave the player hidden or held.
- A vehicle sinking while it is the mission car must not crash the mission.
- Walking into water while aiming must put the gun away and stop aiming.

### Task 1: Where the sea is

**Files:** `src/world.rs`

- [x] Test `the_sea_lies_beyond_the_beaches`: `in_sea` at the jet ski's mooring (784, 6816), at (6000, 9800) and at (11900, 3000); not at the spawn, nor at (6000, 9000); `solid` is false and `blocked` true somewhere on the s1 line.
- [x] Test `beach_rocks_are_solid`: a black pixel of `mp3col` under a `map_prt_03` piece is `solid`.
- [x] `CollisionWorld { coast: Vec<CoastPiece>, tiles: HashSet<(i32, i32)> }`, `pub fn in_sea(&self, Vec2) -> bool`, `pub fn solid(&self, x, y) -> bool`; `blocked` = `solid` or a shoreline.
- [x] `player::solid_at(collision, x, y, radius)` beside `blocked_at`.

### Task 2: Swimming

**Files:** `src/player.rs`, `src/weapons.rs`, `src/grapple.rs`

- [x] Test `walking_into_the_sea_starts_a_swim`: a step into the sea makes `swimming()`, `z` between -27 and -23; walking out ends it.
- [x] Test `a_swimmer_is_as_fast_as_the_original`: top speed 3, 5.5 running, 0 once the keys are let go.
- [x] `PlayerState::swimming()`, `PlayerState::dive(position, direction)`; swim step in `walk`; limbs as in the spec; `Swimmer` events for splashes and ripples go through `water.rs`.

### Task 3: Sinking and the jet ski

**Files:** `src/vehicles.rs`, `src/physics.rs`, `tools/crimelife2/make_franky.py`

- [x] Test `cars_sink_and_the_driver_swims`: a car in the sea sinks 3 a step and is gone after 11 steps, with the player swimming 60 ahead.
- [x] Test `the_jet_ski_stays_in_the_sea`: driven at the beach, it stops at the shoreline.
- [x] `VehicleSpec::floats()`, `Vehicle.depth`, `Vehicle.bob`; `JETSKI` handling; Ride for the jet ski; `fk_jetski_*` models.

### Task 4: Water effects

**Files:** `src/water.rs`, `src/world.rs`, `src/audio.rs`, `src/main.rs`

- [x] Test `the_sea_plays_its_frames`: frame after 28 steps is 0 again for the sea; surf at 0.15 a step.
- [x] Ripples, splashes, wake, moving sea and surf; `Sfx::HitWater`.
- [x] In-game screenshots: swimming, the jet ski, a car sinking.
