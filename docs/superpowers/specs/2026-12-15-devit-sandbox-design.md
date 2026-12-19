# Devit City sandbox, pause-menu exit and bike crashes — design

Approved by the user on 2026-12-15 ("yes do it").

## Intent
Devit City (Crimelife 2's town) is a sandbox: no story, but places to go into
and side missions to earn money. Both towns get Crimelife 3's bike crash. The
pause menu gets a way back to the main menu. The user asked for no mistakes, so
each part is tested in the real game before the next starts.

## Goals
1. Pause menu: "MAIN MENU" under RESUME, behind a yes/no question
   ("Leave the game? Unsaved progress is lost."). Yes ends the game and shows the
   main menu; a new game or a load afterwards starts cleanly.
2. Bowling alley faces the right way. Cause: `make_devit.py` overwrites the
   direction an object's create event sets (bowlbuild sets 180) with 0 when no
   arrow on the room plan turns it. Only an arrow may override. Every other
   object whose create event turns it is checked the same way.
3. Interiors in Devit City, built from Crimelife 2's own rooms, the way
   Crimelife 3's interiors are (far away, the town still while inside):
   - SafeHouse1 (home): the save spot is inside, as in Crimelife 2.
   - MuseumIN (art gallery), with its paintings.
   - bowinglIN (bowling alley), with bowling for $50 (room 387) ported.
   - SafeHouse2 (wardrobe house): the wardrobe is inside.
   Doors use Crimelife 2's glowing markers and a short fade.
4. Side missions in Devit City using Crimelife 3's job code: races (5 routes on
   Devit's streets), taxi driver, firefighter, the stolen-car garage, and an
   ambulance job (new; neither game has it — the user didn't name extras, this
   was my proposed pick). Same rewards and achievements as Crimelife 3.
5. Bike crash, from `object2740sbbike`/crossbike collision events: a player-driven
   bike that hits something solid at speed > 7 throws the rider. Armour, if any,
   loses 4 + speed, otherwise health does; sound 240 for walls, 251 for cars.
   The rider (obj_plfallendown, `bodydn*`/`legsdn` models) lands on the far side
   in the travel direction, lies ~30 steps, then stands up; the bike is left
   where it hit, empty. If the far side is solid the rider lands beside the bike.
   Both towns, every bike (street bike, cross bike, Vespas).

## Non-goals
Crimelife 2's story missions; cinema, police station and gun shop interiors;
travel between towns.

## Anti-goals
Invisible walls made by hand; changes to Seaside City's behaviour other than the
bike crash and the menu button; editing generated assets instead of the tools.

## Approaches
- Interiors: (a) convert Crimelife 2 rooms with the same converter as the town
  (chosen: faithful, reuses `gml.py`); (b) reuse Crimelife 3 rooms — wrong
  look; (c) model by hand — not source-faithful.
- Side missions: (a) make Crimelife 3's jobs take per-town data (chosen);
  (b) separate Devit job code — duplication.
- Bike crash: (a) a player state "fallen" in `player.rs` driven by a message
  from `vehicles.rs` (chosen); (b) a separate actor entity like the original
  object — would have to hand camera and control back and forth.

## Left to the builder
Race routes, taxi/fire/ambulance addresses on Devit's streets; exact fade
timing; where the interiors are placed in the world.
