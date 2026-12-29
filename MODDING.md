# Modding Crimelife: Rebuilt

A mod is a folder. It can replace the game's pictures, sounds and models,
make vehicles faster or slower, and run a script that reacts to what the
player does. `examples/mods/hello/` is a working example of all four.

## Where mods go

The game makes a `mods` folder beside its save the first time it starts:

| System  | Folder                                      |
|---------|---------------------------------------------|
| Linux   | `~/.local/share/crimelife3/mods/`           |
| Windows | `%APPDATA%\crimelife3\mods\`                |

`Settings > Mods > OPEN FOLDER` opens it. When the save is moved with
`CL3_SAVE=/some/file.txt`, mods are in `/some/file.mods/`.

Each mod is a folder of its own inside `mods`:

```
mods/
  disabled.txt          the mods that are turned off, one folder name a line
  hello/
    mod.toml            name, author, version, description
    tuning.toml         vehicle handling
    main.rhai           the script
    assets/             files that replace the game's
      textures/s_tex_heli1_0.png
```

Every part is optional. A folder whose name starts with `.` is skipped.

## Turning mods on and off

`Settings > Mods` lists every mod with what it holds (FILES, TUNING,
SCRIPT), and any problem in red. Click a mod, or pick it and press Enter,
to turn it on or off; that writes `disabled.txt`. **Changes take effect
the next time the game starts.**

## Load order

Mods are taken in the order of their folder names, A to Z, ignoring case.
When two mods replace the same file, **the first one wins**. To put a mod
first, rename its folder, for example `01-my-mod`. Vehicle tuning follows
the same rule. Every script runs, in that same order.

## mod.toml

```toml
name = "Hello Mod"
author = "Your Name"
version = "1.0"
description = "What it does, in a line"
```

Without it, or when it can't be read, the mod is still listed under its
folder name, and the problem is shown.

## Replacing files

Put a file in `assets/` at the same path it has in the game's own
`assets` folder, and the game uses yours:

| Folder           | What it holds                                   |
|------------------|-------------------------------------------------|
| `textures/`      | every picture: car paint, walls, menus, the HUD |
| `models/`        | 3D models (`.mod`)                              |
| `audio/`         | sounds (`.wav`) and music (`.ogg`)              |
| `interiors/`     | the inside of buildings                         |
| `torina/`        | the Torina City town file and its parts; `torina/sheepway/` has the levels and shapes of the cinema's arcade game |

What passers-by say is in `audio/voices/peds/`, one `.ogg` file for each line.
The police's lines there begin with `cop_` and the West Gang's with `gang_`.
Sounds of blood and breaking bones are in `audio/gore/`.

While it snows (25 to 29 December), the ground comes from `textures/snow/`,
under the same names. A mod that changes the ground can bring its own snowy
copy there; without one, the game's snow lies on it.

Keep the name, the format and, for pictures, the size of the file you
replace. A replacement texture can be any PNG, but the model it wraps
round expects the same layout. Collision maps (`collisions/`) can't be
replaced, so a mod can't open walls or close streets.

## tuning.toml

```toml
# Each number multiplies the game's own, from 0.25 to 4.
[vehicle."Mustang (CL3)"]
speed = 1.3          # top speed
acceleration = 1.5   # how quickly it gets there
turning = 1.0
brakes = 1.0
```

Leave out what you don't change. Numbers outside 0.25 to 4 are brought
inside, and the Mods page says so. Names are not case-sensitive; these are
the vehicles:

Mustang (CL3), Lowrider, Golf, Probe, Mercury, Taxi (CL3), Ram, Smart,
H2 (CL3), Van, Fire truck, Ambulance (CL3), Police car (CL3), FBI truck,
Cross bike, Street bike, Vespa, Delivery Vespa, R8, Gallardo, Tank,
Jet ski, Helicopter, Bus, Buick, Box truck, BMW, H2 (CL2),
Police car (CL2), Rio, Pickup, Ambulance (CL2), Taxi (CL2), Mustang (CL2),
School bus, Forklift, Chopper

Shop prices and weapons can't be tuned. To change what the player starts
with, use `on_new_game` in a script.

## Scripts

`main.rhai` is written in [Rhai](https://rhai.rs/book/), a small language
that looks like JavaScript and Rust:

```rust
let count = 0;                       // a variable
fn on_key(key) {                     // a function
    if key == "F5" {
        give_money(1000);
        message(`You have $${money()}`);
    }
}
```

The top of the file runs once, when the game starts. After that the game
calls these functions when they are in the script:

| Function                  | When                                              |
|---------------------------|---------------------------------------------------|
| `on_new_game()`           | a new game begins (before `on_start`)             |
| `on_start()`              | a game begins, new or loaded                      |
| `on_key(key)`             | a key goes down while playing                     |
| `on_enter_vehicle(name)`  | the player gets in or on a vehicle                |
| `on_exit_vehicle(name)`   | the player gets out                               |
| `on_wasted()`             | the player dies                                   |
| `on_step()`               | every step of the game, 30 times a second         |

Scripts don't run in menus, during the intro, or while the game is paused,
and `on_key` doesn't hear keys pressed while a shop or a dialog is open.

Keys are named in capitals: `"A"` to `"Z"`, `"0"` to `"9"`, `"F1"` to
`"F12"`, `"SPACE"`, `"ENTER"`, `"LEFT"`, `"RIGHT"`, `"UP"`, `"DOWN"`,
`"NUMPAD1"`, `"SHIFTLEFT"`, `"CONTROLLEFT"`, and so on. Keys the game
already uses (W, E, Space, ...) still do their own job as well, so pick
F-keys or the number pad for your own.

### What a script can do

**Messages**

| Function         | What it does                                                  |
|------------------|---------------------------------------------------------------|
| `message(text)`  | shows a line at the top of the screen for 4 seconds; up to 6 wait their turn; at most 120 letters |

**Money and the player**

| Function                         | What it does                                  |
|----------------------------------|-----------------------------------------------|
| `money()`                        | the player's money                            |
| `set_money(n)`, `give_money(n)`  | sets or adds to it (`give_money(-50)` takes); never below 0 |
| `health()`, `set_health(n)`      | 0 to 100; while alive it stays at least 1     |
| `armor()`, `set_armor(n)`        | 0 to 100                                      |
| `wanted()`, `set_wanted(n)`      | police stars, 0 to 6                          |
| `god()`, `set_god(true/false)`   | can't be hurt                                 |
| `give_all_weapons()`             | every weapon, with ammo                       |

**Where and when**

| Function                    | What it does                                        |
|-----------------------------|-----------------------------------------------------|
| `player_x()`, `player_y()`, `player_z()` | where the player is                    |
| `city()`                    | `"Seaside City"` or `"Torina City"`                 |
| `indoors()`                 | true inside a building                              |
| `vehicle()`                 | the name of what the player drives, or `""`         |
| `hour()`, `minute()`        | the time of day                                     |
| `set_time(hour, minute)`    | sets it                                             |
| `steps()`                   | steps since the scripts started                     |
| `teleport(x, y)`            | moves the player; only on foot, outdoors and within the town they are in, and returns false otherwise. A spot inside a wall is refused too, with a line in the game's log |
| `spawn_vehicle(name)`       | puts a vehicle beside the player, by a name from the tuning list. Returns false indoors or for an unknown name; with no room beside the player, nothing comes and the game's log says why |

**Remembering things**

Variables made at the top of the file are gone by the time the game calls
a function, so use these to keep values between calls:

| Function              | What it does                                         |
|-----------------------|------------------------------------------------------|
| `set_var(name, value)`| keeps a value                                        |
| `get_var(name)`       | gets it back, or `()` when there is none             |
| `has_var(name)`       | whether there is one                                 |

They last until the game is closed; they are not saved.

**Chance**

| Function           | What it does                       |
|--------------------|------------------------------------|
| `random(lo, hi)`   | a whole number from lo to hi       |
| `random_float()`   | a number from 0 up to, not including, 1 |

`print(...)` writes to the game's log, for finding mistakes.

### Limits

A script can't open files, use the internet, load other scripts, or use
`eval`. Each call may run up to 500,000 operations; a script that runs
longer, or that has a mistake, is **turned off** until the game starts
again. The game shows `MOD NAME: SCRIPT ERROR, TURNED OFF` and the Mods
page shows the mistake with its line number. Other mods carry on. Text is
capped at 64 KB, and lists and maps at 10,000 entries. The script file may
be up to 1 MB.

## Making a mod, step by step

1. Copy `examples/mods/hello` into the mods folder and rename it.
2. Change `mod.toml`.
3. Start the game and look at `Settings > Mods`: it should be ON, with no
   red line.
4. Change things, and start the game again to see them.

## Sharing mods

Share your own scripts, tuning and pictures. Don't share files taken
from the original Crimelife 3: they are copyrighted.
