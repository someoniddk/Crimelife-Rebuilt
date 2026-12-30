# Ragdolls for the player and the friends, and a Performance page

Approved by the user on 2026-12-29. Follows `2026-12-29-ragdolls-design.md`.

## Why

The dead go limp; the player and the friends of the Horizon phone still fall as in
the original. And the game should run well on slower computers and phones.

## Ragdolls

- The player goes limp when run down by a car, thrown off a bike, falling out of the
  sky, and when all health is gone. Small hits and a landing in water stay as they are.
- Friends go limp when they have no health left.
- Getting up: from how they lie, smoothly onto hands and knees, then to their feet, on
  free ground (never in a wall, a car, or the sea). The camera follows the body.
- Rules stay: harm, `SPARED`, the time to be rescued, helping up, the hospital. A
  knockdown may last a little longer, until the body lies still, but never without end.
- `Ragdolls` off: everything as before.

## Performance page (a tab of its own)

Preset (Low, Medium, High, Custom), 3D resolution (50, 67, 75, 100 %; menus and text
stay sharp), FPS limit (Off, 30, 60, 120, 144), View distance (moved here, really skips
what the haze hides, new `Very low`), Smooth edges and Vertical sync (moved here),
Traffic (Few, Original), Rain and snow (Less, Full), Blood and body parts kept (Few,
Full), Moving ragdolls at once (6, 12, 36).

- What the player has chosen so far stays. The saved numbers of `distance` keep their
  meaning although `Very low` is new.
- Each option is measured before and after. One that does not help is left out, and the
  user is told.

## Approaches

1. **Blend from the limp pose to a real getting-up movement (chosen).** More work, no
   visible snap.
2. Snap to the old lying pose, then get up as before. Simple, but the body jumps.

## Measured (2026-12-29)

Software rendering stands in for a slow graphics card, at 1844x1047; milliseconds for a frame.

| | ms |
| --- | --- |
| High | 111 |
| 3D resolution 75 / 67 / 50 % | 82 / 75 / 56 |
| View distance Normal / Low / Very low | 94 / 90 / 85 |
| Smooth edges off | 58 |
| Rain full / less | 124 / 113 |
| Medium / Low | 93 / 33 |

36 people struck down at once on the RTX 3060, the slowest 5 % of frames: 8.7 ms with 36 moving ragdolls, 6.4 with
12, 5.3 with 6. Left out, as agreed: Traffic (4 instead of 7 cars in view: 2 to 5 %) and Blood and body parts kept
(2 to 5 % on a street full of them).
