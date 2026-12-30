# Crimelife: Rebuilt in a headset

**Experimental, work in progress.** A prototype for standalone Quest headsets: the whole game, seen out of the
player's own eyes, with their own hands. It is the Android app
([packaging/android](../android/README.md)) built with the feature `vr` and with its own
manifest. The headset is reached by OpenXR.

On a Quest 3 it runs at about 72 pictures a second, which is also what it asks the
headset for at first. Most of the details below were checked only in a simulated headset
on a computer (Monado's remote driver).

## Building it

Everything the Android app needs, and `curl` for the OpenXR loader by Khronos, which
is fetched once and checked against its fingerprint.

```bash
packaging/quest/build.sh
~/Android/Sdk/platform-tools/adb install -r target/android/crimelife-rebuilt-quest-*-arm64-v8a.apk
```

The headset needs its developer mode turned on. The app is called
*Crimelife: Rebuilt VR* and lies beside the one for phones, with saves of its own in
`Android/data/io.github.someoniddk.crimeliferebuilt.vr/files/crimelife3/`. The first start
unpacks the game and stays dark meanwhile.

On a computer with a running OpenXR headset: `cargo run --release --features vr`. Without
a headset the same program plays flat.

## Controls

| On foot | |
| --- | --- |
| Left stick, click it | Walk, run |
| Right stick | Turn; up jumps, down crouches (ducking does as well) |
| Grip at the hip, over the shoulder, on the other side of the chest | Draw a small gun, a long gun, a grenade. Open the hand and it goes back |
| X | Next weapon, without the holsters |
| Trigger | Fire. Grenades fly as the hand throws them when the trigger is let go |
| Other hand, grip at the front of the gun | Hold it with both hands: steadier, and it kicks less |
| A, or the right stick up without a gun | Drop the magazine; jump |
| Other hand, grip at the belt | Take a new magazine or shells and put them in; pull the slide if the gun was empty |
| Point an empty hand at a gun, grip, flick | It flies into the hand |
| Punch | Punches |
| B, Y | Pay or use, get in |
| X held, menu held | Phone, map |
| Menu | Pause |
| Both sticks clicked | This is ahead, and this is how tall I am |

| In a vehicle | |
| --- | --- |
| Triggers, left stick | Gas and brake, steer |
| A, left grip, right grip | Handbrake or climb, wheelie or descend, fire |
| Y | Get out |
| Right stick, X | Radio, songs, side jobs: Settings > CONTROLLER has the list |

In menus the laser of either hand points and its trigger clicks. Settings > HEADSET
has the turning (30, 45, 90 degrees or smooth), the gun hand, reloading by hand or with
one button, driving from the seat or from behind, the HUD in front of the eyes or over the
wrist, and 72, 90 or 120 pictures a second. Films, menus without a game, bowling and the
arcade are on a large screen.

## How it works

All of it is in `src/vr/`; the rest of the game has only small doors for it.

- `mod.rs`: starts OpenXR, lays the player's room into the town (20 pixels are a metre),
  and lets the figure follow whoever walks about in the room, but not through walls
- `input.rs`: controllers and head; `control.rs`: what the buttons do
- `rules.rs`: how hands behave, without Bevy, and tested. Ideas and numbers are from the
  Chasms VR Framework by chasmlol (MIT, see `LICENSE-CHASMS`):
  holsters on the body, magazines, two-handed aiming, gravity gloves, punches, the steady aim
- `hands.rs`: holds the guns and moves the arms of the figure
- `panel.rs`: HUD, menus and films on a picture in the room

## What is missing

- **A thorough test on a real headset**: 90 and 120 pictures a second, comfort, whether
  every gun lies well in the hand, taking the headset off and on, and whether the app comes
  back by itself after the first start has unpacked the files
- Both eyes are drawn one after the other (no multiview), and the edges are as sharp as the
  middle (no foveation). That is where speed can still be won
- Car interiors: the original's windows are painted, so one looks out over the roof
- The scope of the sniper rifle; bows, climbing by hand and bare-hand tracking
- Moving parts on the guns: slide and magazine do not move on the model
