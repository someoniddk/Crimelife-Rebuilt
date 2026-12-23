# Torina Water, Rotor and Mods Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Real water in Torina City, a rotor that visibly spins, and mods (file replacement, vehicle tuning, Rhai scripts) with a Mods settings page.

**Architecture:** Torina water is a flood-filled grid in `TorinaPlan`, answered by `CollisionWorld::in_sea`. The rotor angle accumulates in `Flight`. Mods are scanned once at start by `src/mods.rs` (before Bevy's `AssetPlugin`), feeding a layered asset reader, `modelfmt::asset()` for direct file reads, tuning patches, and `src/scripting.rs` (Rhai bridge).

**Tech Stack:** Rust 2021, Bevy 0.19, rhai (sync), toml.

**Spec:** docs/superpowers/specs/2026-12-22-torina-water-rotor-mods-design.md

## Global Constraints
- 0 warnings, all tests pass: `export PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig LD_LIBRARY_PATH=/tmp/cl3-alsa/lib; cargo test`
- No copyrighted assets added to the repository.
- A failing mod never crashes the game.

## Review Focus
- A mod folder without `mod.toml`, or with a broken one: it still loads with the folder name, and the error shows on its page.
- A script with an endless loop: it is stopped by the operation cap, the mod's script is turned off, and the game goes on.
- Swimming from a Torina beach into the sea and back: the player swims, then walks again.
- A hole in the ground inside Torina: still a wall, not water.
- A mod replacing a file that the game reads directly (not through Bevy), such as a `.wav`: it is used.

---

### Task 1: Rotor that spins
**Files:** `src/flight.rs`, `src/vehicles.rs`
- [x] `Flight.spin` (degrees a step) and `Flight.angle`. `fly` sets `spin = 24 + random(12)`; `settle` lowers `spin` by 0.5 a step down to 0. Both add `spin` to `angle` mod 360.
- [x] `tilt_vehicles` turns the rotor to `angle`. For a big step, the rotor turns the short way forwards: `Stepped` would take the shortest way, so the in-between turn is kept under 90° per frame by drawing at `angle`, with a step of at most 36°.
- [x] Blur disc child (`RotorBlur`), visible when `spin > 12`.
- [x] Tests: `the_rotor_turns_round`, `the_rotor_spins_down`.

### Task 2: Torina water
**Files:** `src/torina.rs`, `src/world.rs`, `src/vehicles.rs`, `src/main.rs`, `src/water.rs`
- [x] `TorinaPlan.water: Vec<bool>`, filled by `flood_water()` after parsing. `pub fn sea(&self, point) -> bool`: off the grid → true; else `water[patch]`.
- [x] `blocked` = solid there || (not land && not water). `in_sea` for Torina = `plan.sea(point)`, inside the town's bounds.
- [x] Sea drawn at −3 with `Sea::material`. Water systems run in both towns.
- [x] `MOORINGS` for the jet ski in both towns; `moor_vehicles` uses the town's mooring.
- [x] Tests: `torina_has_sea_and_no_lakes`, `a_swimmer_reaches_torina_sea`, `a_jet_ski_floats_off_torina`.

### Task 3: Mod loading and file replacement
**Files:** `src/mods.rs` (new), `src/modelfmt.rs`, `src/main.rs`, every `asset_root().join` call site
- [x] `pub struct ModInfo { folder, name, author, version, description, root, enabled, has_assets, has_tuning, has_script, problem: Option<String> }`, `pub fn scan(dir) -> Vec<ModInfo>`, `pub fn installed() -> &'static [ModInfo]` (OnceLock), `disabled.txt` read and write.
- [x] `modelfmt::asset(rel: &str) -> PathBuf`: the first enabled mod with `assets/rel`, else the game's.
- [x] `ModReader`: Bevy `AssetReader` over the mods' `assets/` folders plus the game's, registered as the default source.
- [x] Tests: `mods_are_found_in_order`, `a_broken_mod_toml_still_lists`, `a_disabled_mod_replaces_nothing`, `a_mod_file_wins`.

### Task 4: Tuning
**Files:** `src/mods.rs`, `src/vehicles.rs`, `src/physics.rs`
- [x] `tuning.toml` parsed to multipliers by vehicle label. `Handling::tuned(&self, t) -> Handling`. A system swaps `Vehicle.spec` for a leaked, patched copy on `Added<Vehicle>` (`is()` keeps it the same vehicle).
- [x] Test: `tuning_makes_a_car_faster`, `tuning_is_clamped`.

### Task 5: Scripting
**Files:** `src/scripting.rs` (new), `src/main.rs`
- [x] Rhai engine with limits; per-mod AST, vars map, and an `alive` flag. The bridge has a view and orders; setters update the view and queue orders, which are applied after each call.
- [x] Callbacks as in the spec. Keys are collected in Update and drained in FixedUpdate.
- [x] Tests: `a_script_gives_money`, `an_endless_script_is_stopped`, `vars_last_between_calls`, `key_names`.

### Task 6: Mods page, docs
**Files:** `src/menu.rs`, `MODDING.md`, `examples/mods/hello/`, `README.md`, `AGENTS.md`
- [x] MODS tab: list, toggle, open folder, restart note.
- [x] In-game check by screenshot: Torina swim, jet ski, spinning rotor, Mods page, the example mod running.
