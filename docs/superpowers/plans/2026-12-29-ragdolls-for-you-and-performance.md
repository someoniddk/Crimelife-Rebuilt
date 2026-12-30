# Plan: ragdolls for the player and friends, Performance page

Design: `../specs/2026-12-29-ragdolls-for-you-and-performance-design.md`. Test first, one
part at a time; physics tests about 20 times; look at every scene in the running game.

1. `rig.rs`: where each of the nine parts of a `Pose` is, and the joints' places for given
   parts. Test: putting a pose's own parts back changes nothing.
2. `ragdoll.rs`: `Limp` (falls, then rises) for those who may get up again. Their meshes
   stay on their joints; the joints follow the bodies. `Ragdoll` works without a `Ped`.
3. `player.rs`: car, bike, sky, no health. The fall out of the sky keeps its checked way
   and the body hangs limp on it until near the ground. Sea: swims as before.
4. Getting up: blend to hands and knees on free ground, kneel, stand. Tests: walls, cars,
   sea, rooms, helped up, hospital, teleported meanwhile, setting off.
5. `companions.rs`: friends without health, and helped up.
6. `settings.rs`, `menu.rs`: page and options; old files keep their meaning. Then each
   option: 3D resolution, limit, distance, traffic, weather, blood, ragdolls.
7. Measure each option on the graphics card and on a slow (software) renderer.
8. Full suite, scenes, Android build, README, AGENTS.md.
