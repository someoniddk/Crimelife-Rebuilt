# Seaside City water

## Intent

Make the sea around Seaside City part of the game, as in Crimelife 3: one can
walk into it and swim, ride the jet ski, and lose a car that is driven into it.
The sea and the surf move. Torina City comes later.

## What the original does (from the dumped objects)

- `sea_par` (5575) marks the sea: each coast piece `map_prt_03*` creates one
  child at its corner `(-576, -576)`, scaled 4.5, whose mask is a
  `mapcolseaside*` picture (black is sea). Next to it a `prtseaout*` child
  (`seaout_par`, 5588) carries the shoreline, `s*.gif`.
- `obj_player` touching the sea puts the weapon away (`global.weapon = 0`),
  throws three splashes (5602) if moving, and becomes `objplswiming` (5574).
- The swimmer: W/A/S/D add 1 to the motion towards the camera's way; speed
  is cut to 3, or 5.5 while running; letting go of the keys stops it. The
  usual walk cycle runs, but the body leans by -10, both upper arms turn by
  `20 + rot5 * 2` and both forearms by `rot6`; it is drawn at `z = -25 +
  swimz`, without shins. `swimz` drifts by `random(0.4)` a step, turning
  round at -2 and 2. Moving faster than 1 it keeps one ripple (5586) on the
  water: an additive 30 x 30 floor at -2.5 that plays `sprite5100` from
  frame 4 back to 0, 0.2 a step. It turns back into the player on the beach
  (`sand_par`) or the shoreline. Walls stop it.
- A car touching the sea stops, throws three splashes each step and sinks 3
  a step; below -30 the driven car plays `hit_water` (sound 638), puts the
  swimmer 60 ahead and to the side and is gone. Traffic sinks the same way
  and is gone below -20.
- The jet ski (5580 parked, 5581 ridden) is a car of mass 1400 and turning
  rate 2 that bobs like the swimmer and stops at the shoreline. Faster than
  4 it throws two splashes 15 to each side and draws a wake (5584): a floor
  from `-140 - speed * 7` to 30 behind it, 50 wide, one of the three frames
  of `sprite5099` at random, alpha 0.6. Its rider is `legsonjetski` and
  `bodyonjetski_0..3`. One floats at (784, 6816).
- `obj_SkySea` plays the 14 frames of `tex_sea` at 0.5 a step, alpha 0.6,
  repeating every 240 units; the surf of the coast pieces plays the 10
  frames of `tex_seaside` at 0.15 a step, additive.

## Design

- **Water.** `CollisionWorld` keeps the coast pieces apart: the shoreline
  masks still stop people on foot and the police (`blocked`), but not the
  player, the player's swimming, or cars (`solid`). `in_sea` is true where a
  coast piece's sea mask is black, and beyond every map tile (the open sea
  around the island). `map_prt_03dfix` gets its real shoreline (`s8fix`) in
  place of its sea mask, `object7208` gets `s7fix`, and the beach rocks of
  `map_prt_03` (`mp3col`) become solid.
- **Swimming** as above, in `player.rs`; the shins, the shadow and any gun
  are hidden while swimming. The camera stays at the water.
- **Sinking.** Any vehicle but the jet ski whose middle is in the sea sinks
  as above. The player in it comes up swimming 60 ahead of it. Mission and
  parked cars sink the same way.
- **Jet ski.** Rideable with the key of cars, from the water or the beach;
  leaving it puts the player in the water beside it. It cannot leave the sea
  and cannot pop a wheelie or throw its rider. Franky gets a seated pose of
  his own. Left more than 1500 away from its mooring, out of the player's
  sight, it is put back there.
- **Effects.** Moving sea and surf, ripples, splashes and the wake as above,
  in a new `water.rs`; `hit_water` as a sound.

## Approaches considered

1. Faithful port of the original's water objects onto the existing collision
   chunks (chosen): the masks are the original's own, so the sea ends where
   the art shows it.
2. Water where the ground lies below the sea surface: no new data, but the
   beach slope would decide by the height map, which does not line up with
   where the original lets one swim.
3. A hand-drawn water outline: simple, but a copy that can drift from the art.

## Left to the builder

Exact entry and exit hysteresis, the swimmer's camera height, and the jet
ski's seated height over the water, judged in screenshots.
