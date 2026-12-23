# Torina water, a spinning rotor, and mod support

## Why

The user wants Torina City's sea to work like Seaside's, the helicopter's rotor
to look like it spins, and mods, including scripting, "because people want to
do modding for it".

## Approaches

- **Rotor.** (a) Keep the original's random 24–36° shiver (`elicdir`), which
  never goes round. (b) Add those degrees up so the blades really turn, plus a
  faint blur disc. Picked: (b), because (a) is what looks broken.
- **Torina water.** (a) Make all of Torina's "no ground" water. That would also
  flood the small holes inside the town. (b) Water is only "no ground" that
  joins the open sea, found by a flood fill from the edge of the map. Picked: (b).
- **Scripting.** (a) Lua (`mlua`), which needs a C build and can reach the
  file system unless it is locked down. (b) Rhai, a pure-Rust language made for
  embedding. It has no file or network access, and its work per call can be
  capped. Picked: (b).
- **Replacing files.** (a) Copy mod files over the game's own. (b) Look in each
  mod's `assets` folder before the game's, both for Bevy's asset server (a
  custom asset reader) and for the files the game opens itself. Picked: (b),
  because nothing of the game's own is changed.

## What gets built

### Rotor
- `Flight` keeps the rotor's turned angle and adds `24 + random(12)` each step
  while someone flies it. With nobody at the stick, it spins down over about
  2 seconds and then stops.
- A see-through disc under the blades (rotor-sized, alpha about 0.25). It shows
  only while the rotor turns fast.
- The rotor's in-between frames always turn forwards (no wagon-wheel effect).

### Torina water
- `TorinaPlan` gains a `water` grid: patches that are not ground, have nothing
  solid in them, and join the edge of the map. Anything off the map but inside
  the town's bounds is water too.
- `CollisionWorld::in_sea` answers for Torina. `solid` stops at ground holes
  that are not water, as it does now, but lets you into the water.
- The result: swimming, sinking cars, the helicopter sinking when it lands on
  water, splashes, ripples, the jet ski, and the trainer spawning a jet ski on
  Torina's water all work as in Seaside.
- The Torina sea is drawn at Seaside's level (−3, so swimmers and the jet ski
  sit right) with Seaside's moving waves (`Sea::material`).
- A moored jet ski at a Torina beach (`vehicles::MOORINGS`, one per town).
- Water systems that ran only in Seaside now run in both towns.

### Mods
- **Folder:** `mods/` beside the saves (`progress::data_file("mods")`), made
  on start if it is missing. Each mod is a subfolder.
- **Turning mods on and off:** every mod is on unless its folder name is listed
  in `mods/disabled.txt`. Mods load in alphabetical order of folder name; for a
  file that several mods replace, the first one wins.
- **`mod.toml`:** `name`, `author`, `version`, `description`, all optional (the
  name defaults to the folder's).
- **`assets/`:** a file at the same path as a game file (for example
  `assets/textures/s_tex_heli1_0.png` or `assets/audio/0666_helicopter_loop.wav`)
  is used instead of the game's. This covers textures, models, sounds, music,
  fonts and data.
- **`tuning.toml`:** per vehicle, by its name in the trainer (for example
  `[vehicle."Mustang (CL3)"]`). Values are multipliers: `speed`,
  `acceleration`, `turning`, `brakes`. Each is clamped to 0.25–4.
- **`main.rhai`:** the script. The game calls these functions if the script
  defines them:
  - `on_start()`: a game is being played, new or loaded;
  - `on_new_game()`: only for a new game;
  - `on_step()`: 30 times a second while playing;
  - `on_key(key)`: a key was pressed while playing (`"K"`, `"5"`, `"F5"`,
    `"NUMPAD1"`...);
  - `on_enter_vehicle(name)` and `on_exit_vehicle(name)`;
  - `on_wasted()`.
- **What a script can do:**
  - show a message;
  - read and set money, health, armor, wanted level and time;
  - read where the player is and the town;
  - know what vehicle the player is in;
  - teleport the player (on foot, outdoors, in the same town);
  - spawn a vehicle by name beside the player (counts under the trainer's
    limit of 10);
  - give all weapons;
  - turn god mode on or off;
  - get a random number;
  - read the count of steps;
  - keep values between calls (`set_var` / `get_var`);
  - write to the log (`print`).
- **Safety:** each call is capped at 500,000 operations, with call depth,
  string and array limits. If a script fails, that mod's script stops for the
  session, an on-screen message names the mod, and the Mods page shows the
  error. The game never crashes because of a script.
- **Mods page:** a new MODS tab under Settings. It lists each mod (name,
  author, what it has: files, tuning, script, and its status) and has an
  ON/OFF toggle, an "OPEN MODS FOLDER" button and the line "Changes take
  effect when the game is restarted".
- **Docs:** a `MODDING.md` with the full script reference and an example mod
  in `examples/mods/hello/`.

## Non-goals
- Prices in mods (they are spread over many shops). Starting money is done with
  `on_new_game()` instead.
- New models or vehicles, or new missions.
- Reloading mods without a restart.

## Constraints
- No original assets go in the repository beyond what is already there. The
  example mod ships without copyrighted files.
- `cargo build` and `cargo test` must pass with 0 warnings. New crates: `rhai`
  (feature `sync`) and `toml`.
