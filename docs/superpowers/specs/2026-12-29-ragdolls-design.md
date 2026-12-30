# Ragdolls

**Why:** every death looks the same; the user wants people to react to a hit with
the animation there is, and then go limp by real physics (Avian).

**Goals**
- Shot or beaten: the knees buckle as before, then the ragdoll takes over, pushed by the hit.
- Car, shotgun, blast: a flinch for an instant, then they fly limp. Burning: run as before, limp when they collapse.
- Bodies are solid: against ground, walls, cars, other bodies and their own limbs
  (the user: nothing may go into another model).
- Wounds, burns and lost limbs stay. Pool, money and gun appear where the body comes to rest.
- They freeze once still. With more than 12 moving, those who are down already freeze
  early; whoever dies while 36 are falling does it as in the original.
- Settings > Graphics > Ragdolls, on by default; off is the original's way of dying.

**Not now:** the player and the friends when knocked down (getting up from any pose needs an animation).

**Approaches:** Avian 0.7 (fits Bevy 0.19; picked by the user) or physics by hand as for torn
off limbs (no new library, but joints are the hard part). Crimelife 4's `ragdoll.rs` is the model.

**How:** `src/ragdoll.rs`. Bodies are entities of their own that nobody sees; the joints of the
figure (`rig.rs`) follow them through `Stepped`. The town has no 3D walls, only masks and heights:
boxes are made around each falling body from `CollisionWorld`. Cars are kinematic boxes near bodies only.
