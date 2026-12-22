# The helicopter and the trainer

## Why

The user wants Crimelife 3's helicopter flying, and a hidden trainer to play
around in either town: spawn vehicles, fly, set the time, cheat money and more.
Approved in the conversation of 2026-12-22 ("yeah run it").

## The helicopter

Crimelife 3 has a helicopter (`object7456heli1` standing, `object7457heli1`
flown; model `helif`, paints `tex_heli1` 0 and 1, rotor `cpad` with
`sprite6580`, skids `background1996`, sound `helicopter_loop`), but no room
places it: the game never shows it. Here it stands in each town and comes
back like the jet ski when it is lost or left far away.

How it flies, from `object7457heli1` (one step = 1/30 s):

- Getting in starts `autoheightgain = 40`: for 40 steps it rises 3 a step and
  takes no orders (120 up).
- Forward: speed + 0.3 up to 17; above speed 2 the nose dips 4 a step to -18.
- Back: speed - 0.7 while above 0; below 1 it backs up, 0.35 a step to -6;
  above speed 1 the nose lifts 4 a step to 18.
- Left / right: 4 degrees a step, the other way when backing; the body leans 4 a
  step to 18. The original cannot turn at speed 0 exactly; **my call:** a
  hovering helicopter turns on the spot.
- Without the keys, nose and lean go back 2 a step. Friction 0.2 a step.
- Climb: 4 a step. Descend: 4 a step, not below the ground, nor below the roof
  of what is underneath (the original's `blockedheight`).
- Buildings stop it below their height, and at least below 40 (`object25`);
  above it flies over. A hit above speed 5 dents it by `4 + speed/2.5` with
  sound 261.
- One gets out only when it has landed (`z < 2`).
- On the sea, landed, it sinks like a car.
- Drawn as the original: body at scale 9.2 lifted 20, skids, rotor at scale
  1.5 x 1.5 x 0.8 lifted 36, turned `24 + random(12)` degrees a step while
  flown; the shadow stays on the ground and only shows below 40.
- No pilot is drawn (the original draws none). `helicopter_loop` is its engine.

Keys (new actions, in Settings > Controls): **Climb** `SPACE` (shared with the
handbrake, which a helicopter has not), **Descend** `LEFT CTRL`. Controller:
climb on the handbrake button, descend on the wheelie shoulder.

## The trainer

Opened with `` ` `` (the key under Esc) or `NUM *`, while playing outdoors or
indoors, not during a cutscene, the main menu, a dialog or death. A key that the
player has given to an action in the settings does not open it. The game stands
still while it is open, as behind every menu. Closed again with the same key,
F or Backspace.

Rows (left/right changes a value, Enter / E / Space does it):

| Row | Does |
| --- | --- |
| SPAWN VEHICLE < name > | Every vehicle of both games, the jet ski and the helicopter. It appears beside the player on free ground (the jet ski on free water nearby, or not at all). At most 10 spawned ones exist; the oldest that nobody drives goes first. |
| FLY ON/OFF | On foot: no gravity or walls, `SPACE` up, `LEFT CTRL` down, `SHIFT` faster. Never into the sea. Off: one falls back down. |
| TIME < 08:30 > | An hour back or forward. |
| STOP THE CLOCK ON/OFF | The time stands still. |
| MONEY < +$1,000 / +$10,000 > | Adds it. |
| HEALTH AND ARMOR | Both full. |
| WANTED LEVEL < stars > | Sets 0 to 5 stars. |
| ALL WEAPONS | Every weapon with five pickups' worth of ammo. |
| GOD MODE ON/OFF | Nothing hurts the player. |
| TELEPORT < HOME / HOSPITAL / HELICOPTER > | On foot and outdoors only. |

**Changed from the conversation:** no teleport to the other town. A saved game
belongs to one town (its jobs, house and arrival), so it stays there.

Fly, god mode and the stopped clock last until the game is closed; money,
weapons, health and the time are saved as usual. Missions and achievements
work as before.

## Approaches

1. **The helicopter as a `Vehicle` with a flag (chosen).** It shares getting
   in and out, damage, explosions, sinking, the HUD, sounds and the camera with
   every other vehicle; its own step replaces the car physics.
2. A separate helicopter entity type: cleaner flight code, but everything
   shared above would be written twice.

The trainer is one `MenuKind::Trainer` of the existing menus (approach 1), not
a new screen, so it looks, sounds and pauses like the rest.

## What must not happen

- A helicopter in the air runs nobody over, is not bumped by cars, does not
  shove the player and knocks over no lamp posts.
- Nobody gets out of a flying helicopter; a fly-mode player does not get into
  a vehicle in mid-air or start swimming.
- The trainer spawns nothing inside walls, cars or (except the jet ski) the sea.
