# AGENTS.md — Crimelife: Rebuilt

## What this project is

Crimelife 3 is an open-world GameMaker 8-era crime sandbox: a GTA-style city with driving, shooting, pedestrians, police/wanted levels, missions, vehicles, weapons, and a large hand-built map. It is trapped in old GameMaker/Direct3D-era technology, so this project revives it as a native Rust + Bevy application.

This is a **source-faithful port/remaster, not a remake**. Preserve the original map, vehicles, pedestrians, weapons, missions, animations, sounds, spawn logic, handling, and visual style. Modernize the platform layer (windowing, rendering, input, audio), not the game design. When the Rust code and the original game disagree, the original wins.

The north star is a playable, clean, faithful version of Crimelife 3 that looks and behaves like the original, without the old engine's limitations.

## Repository layout

- Project root: `/home/alexpoole/AI/Crimelife 3 project`
- Git repository: `/home/alexpoole/AI/Crimelife 3 project/crimelife3-rust` (the parent directory is **not** the repo)
- Original game and reference tools live beside the Rust project:
  - `Crimelife-3_classic (original)/Crimelife3.exe`
  - `OpenGMK-master/` (dump/rawdump tooling)
  - reference screenshots and videos in the project root
- Extracted/decompiled reference data is often under `/tmp/opencode/clref2`; treat it as cache and regenerate it when needed.

Rust modules:

- `src/lib.rs` — app setup, startup order, update-system order, screenshot/quit helpers. `src/main.rs` only calls its `run()`, as an Android app is a library.
- `src/android.rs` — what a phone needs: unpacks the assets at the first start (`files.txt`), folders, hidden bars, starting again. Built by `packaging/android/build.sh`; read `packaging/android/README.md` first.
- `src/vr/` — the game in a headset, only with the feature `vr` (`vendor/` has the changed OpenXR plugins). `crate::in_headset()` tells the rest of the game; without the feature it is always `false`. A new action needs a place in `vr/control.rs`, too. Read `packaging/quest/README.md` first.
- `src/pad/touch.rs` — the controls on the screen, one more controller for `src/pad.rs`. `CL3_TOUCH=1` shows them on a computer, with the mouse as the finger. A new action needs a button there, too (a test checks it).
- `src/pad/bluetooth.rs` — controllers on Android, where `gilrs` finds none: `__wrap_AInputQueue_getEvent` takes their events before winit sees them; `android::controllers` tells their names and axes. `pad::add_up` joins them as on a computer.
- `src/backup.rs` (the user's wish) — when the player shoots at people, every other companion or friend (`joins`) shoots at them and the crowd around them for `LASTS` steps.
- `src/brand.rs` — the name "Crimelife: Rebuilt" and the window's icon. `tools/make_brand.py` makes both pictures and `packaging/windows.res` (icon and description of the Windows program, linked by `build.rs`). The program is `crimelife-rebuilt`, but the folder of the saves stays `crimelife3`: renaming it would lose the players' games. Where the original game, its music or its owner is meant, it stays "Crimelife 3".
- `src/modelfmt.rs` — `.mod` loading, GameMaker→Bevy coordinate conversion, shared mesh builders.
- `src/world.rs` — room 399 reconstruction, map chunks, collision masks, sea/sky.
- `src/player.rs` — player rig, camera, movement, animation.
- `src/npcs.rs` — `pedman1` pedestrian rig, sidewalk movement, pedestrian animation, mission NPC. `State::Burning` is CL3's `burningman`: charred (`background1423`), runs 39 steps at 4, falls for 40, leaves 3 notes.
- `src/island.rs` — the vacation island off Seaside City, with the helicopter.
- `src/flames.rs` — Crimelife 2's flamethrower flames (`object2683`, `Spray` → `Jet`) and the fire on burning people (`Fire`, `sprite2588`). Sounds: `roar` (FixedUpdate, also indoors) plays `Sfx::FlameIgnite`/`FlameRelease`; `sound_flames` (Update) sets the loops `Slot::Flamethrower` and `Slot::Fire` (nearest burning person), silent behind dialogs and the menu. The recordings are cut by the fire part of `tools/convert_sounds.sh` into `assets/audio/fire/`.
- `src/vehicles.rs` — vehicle specs/meshes, drivable cars, HUD/minimap, traffic (active rewrite area).
- `src/weapons.rs` — pickups, held weapons, firing, weapon models.
- `src/triumph.rs` (the user's wish) — the celebration behind `Scene::pass`, for missions, races and jobs. `Notices::pass` hands it the reward, which is already paid and saved; `Triumph::uncounted` only holds back the HUD's number. Everything shown is a function of `Scene::clock` (real time, stands still behind dialogs, ends with death). `GameAudio::duck` lowers everything but `play_clear`. Pictures and sounds: `tools/make_reward.py`; the banner and the jingle are the original's.
- `src/fists.rs` (the user's wish, not in the original) — fighting with bare hands, outdoors, when `WeaponState::selected` is `None`. `fight` runs right after `player::walk`, before `use_weapon`, and leaves it the click when a weapon is in hand. `Blow::COMBO` is left, right, kick; the blow lands in step `lands()` as `Harm` with `Cause::Blow { damage }`, or `Actor::bruise`. In `npcs.rs`, `suffer` staggers the victim, `Ped::brave` men `brawl` back, bystanders and officers who see it react. Townspeople have arms without elbows (`STRAIGHT_GUARD`). Eric's forearm models do not meet the upper arm at their origin: `Outfit::elbow` makes them turn where his sleeve ends (Franky needs none), or they come apart when bent. Sounds: `tools/make_fists.py`. Several fighters take turns (`src/npcs/melee.rs`, the user's wish): `Melee::plan` gives one or, from five on, two the turn for 1 to 3 blows; the others get `Part::Waits` with a place on a ring around the player; whoever is hit loses the turn.
- `src/missions.rs` — story mission state and markers.
- `src/chatter.rs` — what passers-by say (not in the original; the user's recordings from `must add/Voices/Peds`, converted by the last part of `tools/convert_sounds.sh` into `assets/audio/voices/peds/`). `remarks` maps look and `Occasion` to recordings; only `PedKind::Man(4)` (`s_tex_peds_4`, grey hair, olive shirt) says `Boogers`, the user's explicit wish. `npcs.rs` sends `Provoked` for gunfire, wounds, carjackings, hit-and-runs and broken lamps (from the second on), and `fear_guns` for a gun held on somebody (not in the original, the user's wish): they freeze after `FREEZE_STEPS` and run after 3 to 5 seconds (`NERVE_STEPS`), police and gang excepted; `speak` (FixedUpdate) picks one speaker at a time, `listen` (Update) sets the loudness and ends it behind dialogs and indoors. New cries join the original's in `GameAudio::cry_at`.
- `src/audio.rs` — extracted sounds, engine loops, door/horn/collision effects.

- `src/heroes.rs` — who can be played: Eric and Franky (`Hero::CRIMELIFE`), and Binnibon and Gomez (`Hero::MIAMI`, `cheetah()`) behind the hidden button of the character select (`menu.rs`, `What::Secret`, `MainMenu::miami`). Looks, clothes, and the names swapped in mission texts (`tell`; the missions are Franky's for all but Franky). Each has a `Look` of their own on the player, on bikes and on the rope, all hidden but one. The cheetahs are Eric's limbs with `friend_*` bodies that have no head; the head hangs on `player::Head`, the tail is `PlayerTail` (`wag_tail`). Shirts 0-8 and trousers 0-5 are Eric's, then Binnibon's and Gomez's; a shirt's picture also has the skin of the arms on it, so each wearer needs their own (`texture`, made by `tools/make_playable.py`, which also fits head and tail to the poses of `Ride::pose`). A new shirt of Eric's, or a new pose, needs that tool run again. `Friend::contacts` puts a played cheetah last, locked.
- `src/cities.rs` — Seaside City and Torina City: bounds, hospital doors, `in_seaside` run condition.
- `src/torina.rs` — Torina City (Crimelife 2's room `City1`), placed at x = -40000; map, collision, parked cars (plus CL2's cab and CL3's fire engine for the side jobs), guns, health packs and stars, doors. It is the sandbox: no story missions; Weapon-Nation is its only shop.
- `src/arrival.rs` — the bus intro of Torina City (Crimelife 2's `introcam1`, `object2505`, `object2506`, `object2508`); `src/intro.rs` has the taxi of Seaside City and what both share (bars, caption, music, skipping).
- `src/street.rs` — light poles and phone booths that can be knocked over; Torina's lamps (`assets/torina/lamp_*.bin`, `lamp` rows of `places.tsv`) join `CollisionWorld::posts` when the town opens.
- `src/buildings.rs` — Torina's interiors (`home` = `SafeHouse1`, `house2` = `SafeHouse2`, `MuseumIN`, `bowinglIN`, `CinemaIN`), as rooms past `interiors::TORINA_ROOMS`; doors, saving by the bed, the wardrobe. The bus stops at `house2enter` by the museum, so that door is `home`; `house1enter`, near the cinema, is `house2`, which is for sale (`SECOND_HOUSE_PRICE`, save row `second_house`). A saved game goes on at `arrival::home()`. The `weapons` door (CL2's `weaponshop1enter`) leads into Seaside's `GUN_SHOP`.
- Weapon-Nation (`interiors.rs`): `WARES` on the tables (pay key) and the dealer's list (`MenuKind::GunShop`, the glow at `DEALER`); the flamethrower has no table spot. Voice lines in `audio::Line`; the clerk's later recordings (`NEW LINES/`) are converted by the `added` part of `tools/convert_sounds.sh`. `hud_armor.png` is made by `tools/make_armor_icon.py`.
- Weapon pickups (`WeaponState::take`): a new gun is drawn; one already owned only adds ammo.
- `src/bowling.rs` — the bowling game of Crimelife 2's room 387 ($50; 8+ pins pay $100, 7 pay $40). It is drawn inside `alley.bin`, a copy of room 388 without its pins and people, moved by the `alley` row of `lane.tsv` (made by `make_rooms.py::alley`) so its middle lane is the lane of the game; `buildings::open` draws it in place of `lane.bin`, with the hall's black ceiling. Between two games `playing()` is false while the player still is on the lane: whatever concerns friends or the room asks `on_the_lane()`.
- Crimelife 2's vehicles (`vehicles.rs`, `BUICK` … `CHOPPER`, models `cl2_*`): each body is saved already turned and sized as its Draw event does it, so its spec has scale 1 and the event's height as `body_height`. Wheels are `wheel.mod` with that event's positions and sizes. The chopper is saved at the cross bike's scale (6.5) and borrows its rider (`CROSS_RIDE`, moved by `Ride::seat`). Torina's traffic is `TORINA_TRAFFIC` and its police `CRUISER` (`vehicles::roster`, `police_car`); the FBI and the tank stay Crimelife 3's. Names shared with Crimelife 3's cars (Taxi, Ambulance, Police car, Mustang, H2) keep the side jobs and the garage working.
- `src/cinema.rs` — the screen of `CinemaIN` (`object2394`, x 258–638 at y 102, z 10–120): marker, menus (`MenuKind::Cinema`, `Videos`, `Link`; the link box is typed in `dialog.rs`, Escape there does not open the pause menu; `Dialogs::typing` is that box or `MenuKind::Name`), the held player and fixed camera, the hall dimmed with black fog (everything is unlit; the screen's material has `fog_enabled: false`). `src/film.rs` knows nothing of the game: two `ffmpeg` processes (1520×440 RGBA at 30 fps; s16le 48 kHz stereo), the picture following `Song::played_frames` of the mixer's film channel, `yt-dlp` downloads into `progress::data_file("videos")`, deleted when dropped, at most `CACHE_LIMIT` (10) files, `film-*` leftovers cleared at start-up.
- Controllers (`src/pad.rs`): buttons become keys per `Scene` (`keys_for`). `Scene::Cinema` while a film plays (yes = Enter, no = F); `Scene::Typing` for a typed box, whose buttons are `Pad::typing` (`typing_buttons`), because keys pressed for a button are no typed text; `dialog::read_keys` applies them. `Scene::Arcade` (any button = Enter, no = F, Start = Escape); the arcade steers with `Pad::steer` (D-pad, else left stick).
- `src/arcade.rs` — Sheepway 3D, the arcade machine `arcadegame1` of `CinemaIN` (`MACHINE`; `{enter}` offers it, `Question::PlayArcade` "PLAY MINIGAME?"): room 369's title, levels 368, 370, 371, 372. `Game::step` follows Game Maker's order (begin step, keys left/up/right/down, step, friction and motion, collisions, end step) with the original's numbers; the sheep is a disc of radius 24, vehicles the boxes of their masks, pens squares. `play` (FixedUpdate, with the Torina rooms) holds the hidden player at the machine; `show_arcade` (after `cinema::show_cinema`) draws the level at `corner(TORINA_ROOMS + HALLS.len() + 1)`, sets the camera (`camera`: 450 behind, 520 up, 45°), turns the fog off and clears to `c_silver`, and builds the UI (`ZIndex(9)`; `hud::update_hud` hides the town's HUD while `Arcade::open`). After the last life or level 4 (the original went on into the bowling alley), a score for the top ten asks for a name (`MenuKind::Name`), then the table (`Scores`, `progress::data_file("sheepway.txt")`). Sounds `Sfx::Sheep*`, music `audio/sheepway/music.ogg`. Motion added while backing off slows the sheep instead of turning it round, as `motion_add` would.
- Seaside's sea (`world.rs`): each coast piece of `COAST` has a shoreline (`prtseaout*`, `s*.gif`) that `CollisionWorld::blocked` keeps people on foot behind, and a sea mask (`mapcolseaside*`, black is water); `in_sea` is that mask, or anywhere off the map tiles. The player, swimmers and cars use `solid` (`player::solid_at`) and cross the shorelines; the jet ski is held in by `blocked || !in_sea` (`Vehicle::hits`). `map_prt_03` also gets its beach rocks (`mp3col`). Swimming is `PlayerState::swim` (`objplswiming`: z -25, both arms `20 + rot5 * 2`, lean -10, shins hidden by `water::dress_swimmer`); sinking is `Vehicle::depth` (`vehicles::sink_vehicles`, `hit_water`); the jet ski (`JETSKI`, `floats`, `MOORINGS`, one per town, `moor_vehicles`) rides like a car and has Franky's `fk_jetski_*` pose. Torina's sea (`torina.rs`, `SEA_LEVEL` -3): `TorinaPlan::water` is flooded from the edge of the grid through squares with no ground, nothing solid and nothing `raised` (what stands in the water, such as the boat at the pier's end; `pave` and `raise`), so holes inside the town stay walls; `shore` is the water next to anything else, which `blocked` keeps people on foot behind, as `world::on_shoreline` / `in_sea` do for Seaside. `src/water.rs` has the splashes (5602), rings (5586), wake (5584) and the frames of `tex_sea`/`tex_seaside`, which are `Tiles` so that `add_mipmaps` lets them repeat.
- The vacation island (`src/island.rs`, in neither original; pictures and map from `tools/make_island.py`, whose `shore`, `LOW`/`HIGH` and drawn dock and pad must match the module): `MIDDLE` (-7600, 6400), all else relative to it. `island::Plan` in `CollisionWorld` answers `is_land` (makes `in_sea` false, dock included), `on_shoreline` (8 px inside the edge, keeps people ashore), `solid` and `height`. `City::Seaside.bounds()` and the sea mesh reach out to it. Seaside's `HELIPADS` entry is there, and `BERTHS` for four jet skis; `vehicles::homes` lists a town's moored vehicles and `Berth` tells which home each one has (none: the room's jet ski, home 0). `welcome_guests` sends its people as `NewPed::holidaymaker`/`sunbather`: `Ped::stay` keeps them near a place, lets them lie until disturbed, vanish only beyond `HOLIDAY_OVER`, wear no Santa hats and not count for `populate`. `is_warm`: no snowflakes or snow wind near it.
- Wrecks (`src/wrecks.rs`): `burn_and_explode` sends `Effect::Wreck` with the spec and `Vehicle::paint` (keep it up to date when repainting); `vehicles::wreck_parts` lists the same meshes as `spawn_vehicle` in `coloured(.., BURNT)`, so a new part of a vehicle belongs in both. `Wreck::fly` is the throw of `obj_destrcar` (`speed` 0-5, `z_inc` 3-8, gravity 0.5); the root holds place, turn and the tank's pressing, the `Shell` below it the tumbling. Only what was `aloft` lands on roofs.
- Tyres (`src/tyres.rs`): Crimelife 2's `objSmokeSand` and skid marks 959, pictures from `tools/crimelife2/make_dust.py`. Which ground is sand or grass comes from `src/ground.rs`, whose `assets/ground_*.txt` `tools/make_ground.py` reads off the two map pictures: run it again when a map changes.
- Blood: `Effect::Blood { drops }` leaves spots where drops land (`effects.rs`, at most `MOST_SPOTS`); `src/blood.rs` is for those who bleed without being hit just now.
- Gore (`src/gore.rs`, the user's wish, not in the original): every figure is made of `Flesh`, one mesh per `Limb` and pose; `Library::limb` cuts the original's whole-body models by triangle (`Limb::of`). `Harm::hit` says where a bullet or fist lands. `wound` (before `npcs::suffer`) paints on the figure's own copy of the skin (`Body`), `dismember` (after it, from `Slain`) makes `Piece`s, `keep_wounds` repeats both on every new pose. New meshes on a figure need `Flesh`, or they stay clean and never come off. Blasts burn people at once (`Ped::in_flames`). Sounds: `audio::Wet`.
- Ragdolls (`src/ragdoll.rs`, the user's wish, not in the original; `Settings::ragdolls`, off is the original's way of dying): whoever dies buckles (`Dying`) or flinches (`State::Reeling`) and then is `State::Limp`, moved by the library Avian. `Throw` says how they are sent off. The physics is a `World` of its own in the resource `Arena`, run by `fall_limp` inside a system: its schedule must stay single-threaded, or systems of both worlds wait for each other for ever (tests hung that way). Walls are boxes made from `CollisionWorld` around each body (`wall_at`; rooms also get a ceiling), vehicles and people are kinematic. `go_limp` hangs the figure's `Flesh` on nine holders, so wounds and lost limbs stay. Money, pool and gun come once they lie still (`Ped::lies_dead`). Whoever still stands (jammed between furniture) is pushed over; only those who are down may stop early (`is_down`), and more than `Settings::most_falling()` at once die as in the original. The physics is random; run its tests about 20 times.
- The living (`src/ragdoll/living.rs`): the player and the friends carry `Limp` (`Stands`, `Asked`, `Falls`, `Rises`). Their meshes stay on their joints; `hang_limbs` overrides the joints after `rig::pose_joints`. `player::go_limp` and `companions::go_limp` ask for it, `follow_body` and `follow_bodies` keep their position where the body lies. `PlayerState::place` and `Companion::turn_up` end it. Out of the sky the body hangs on `guide` until near the ground, so damage and landing spot stay the original's. Whoever lies on a rock is helped from `beside()`, never measure to `position` for that. The dying keep their height (car roofs, flying) unless over the sea.
- Everything in 3D is drawn with `Paint` (`src/paint.rs`, `src/paint.wgsl`): picture times colour, cut-out, linear haze, nothing else. Do not use Bevy's `StandardMaterial`: its shader costs a phone far more per pixel. `find_solid` draws cut-out materials as opaque where the picture has no holes (`WholePictures`, filled by `textures::add_mipmaps`), so hidden surfaces can be skipped. Bindless `Paint` drew black on the desktop and was left out; without it `NoIndirectDrawing` on the camera is faster. `ClusterConfig::None` crashes Bevy 0.19, hence `Single`. Texture filtering is 2x on Android and 8x elsewhere (`SHARPNESS`). Measured with lavapipe at 1920x1080, distance normal, no smoothing, with the features of a phone: Torina 43.6 ms before, 20.0 after; Seaside 49.4 and 23.8. 75 % 3D resolution no longer gained anything there in Torina.
- HUD: write a `Node` only when it changes (`set_if_neq`), or the whole interface is laid out again every frame.
- Performance (`src/quality.rs`, `Page::Performance`): `Scenery` is on every still mesh of the towns and is hidden behind the haze (not at `High`: outlines show against the sky); below 100 % `FollowCamera` draws into an image that a `Camera2d` shows below the HUD; `limit_frames` sleeps in `Last`. `DISTANCES` is not in order (`NEAR_TO_FAR`), as old settings files hold its numbers. `smoothing()` asks the graphics card, some lack 2x. `PRESETS` must hold each option but vsync and FPS limit. Measured with software rendering (`VK_DRIVER_FILES` of lavapipe, 1844x1047): High 111 ms, 3D resolution 75 % 82, 50 % 56, smooth edges off 58, view distance normal 94, very low 85, Medium 93, Low 33; rain full 124, less 113. Fewer cars and less blood saved 2-5 % at best and were left out.
- Speed of gore: painting runs on the main thread, so it must stay cheap in the dev build, which the user plays. `Splat::near` and the jump over far pixels in `Skin::paint` skip what blood cannot reach, `noise` mixes integers, and `Anatomy::show` builds the picture and its mipmaps once per step, in `keep_wounds`. A hit takes 1 to 4 ms (it was 19 to 33).
- `Settings::gore()` (`Full`, `Classic`, `Off`): whatever shows blood or gore must ask it. `effects.rs` decides about blood, `gore.rs` about limbs and wounds, and `gore::tidy` clears up when it is turned down; blood on the ground carries `Stain`. `Settings::crowd(count)` scales the numbers in `npcs::populate` (not the traffic).
- Drivers of exploding vehicles: `NewPed::blown_out_of` carries an `End`, and `spawn_arrivals` turns it into a `Harm` at once.
- `src/wardrobe.rs` — wardrobes of both towns, after the original's room 790 (Q/E turn by 6 degrees a step). `Dialogs::scene` holds the town still, so `dress_up` moves the figure itself (`Stepped::jump`, `Joint::place`); things only jump while the screen is black. `MenuKind::Wardrobe` still takes the keys, but `dialog.rs` does not draw it.
- Combat music (the user's wish): while `Crime::rampage()`, `radio::play_radio` plays `Station::Classic(COMBAT)` from its beginning, over and over, in place of every station, on foot too; it pauses for a film and the arcade, and shop music keeps quiet (`ambience.rs`).
- Helicopter crashes (the user's wish): `flight::Hit::crashes` is faster than `CRASHING` into something as high as the helicopter; where the height map is empty (edges) it only stops. `burn_and_explode` then calls `PlayerState::fall` for whoever was `aloft`; `Tumble::out_of_the_sky` finds a way down past the houses, `feel_landing` hurts. `world::town_collision()` in tests has no heights, `torina::collision()` does.
- `rig::joined`: leaning beyond 15 to 45 degrees, arms and legs hang on the torso. The original turns each about its own point, which pulls apart whoever lies down; walking is left as it was.
- Police and gang lines: `laws_remarks` and `gangs_remarks` in `chatter.rs`; `Occasion::Pursuit`/`Firefight` go to the nearest `Ped::attacks` while the player is not lost.
- The helicopter: `vehicles::HELICOPTER` (`flies`, `size`, `HELIPADS`; `object7457heli1`, which no room of the original places) is stepped by `src/flight.rs` instead of `CarMotion::step`: `Vehicle::altitude`, `Vehicle::flight` (`autoheightgain` lift of 40 steps, speed to 17, friction 0.2, tilts of 4 to 18). Walls stop it below `flight::roof` (the height of what blocks, at least 40). `Vehicle::airborne()` (above 10) makes `covers` false and `bump` skip it, so nothing on the ground touches it; traffic ignores it. `enter_and_leave` keeps the player in until it is below `flight::LANDED`. Rotor (`vehicles::Rotor`, a child of the chassis at `ROTOR_ABOVE_BODY`, so it tilts with the body; the original keeps it level, which pulls the mast off the roof): the original's `elicdir = 24 + random(12)` is a fresh angle each step, which only shivers, so `Flight::spin` (that much a step, winding down by `SPIN_DOWN` once landed) is added up into `Flight::rotor`; above `BLURRING` the `RotorBlur` disc shows, skids, and `GroundShadow` are set in `tilt_vehicles`. `moor_vehicles` keeps the jet ski and the town's helicopter (`Summoned` ones are left alone). Actions `Climb` / `Descend`. Compare specs with `VehicleSpec::is`, never `std::ptr::eq` (constants have no fixed address).
- `src/phone.rs` — the Horizon phone (`global.mobileshow`, sprites `mobphn`, `navbtns`; pictures from `tools/make_phone.py`). `Dialogs::phone` is deliberately not part of `busy()`: the town goes on. Its keys are swallowed (`keep_keys`) until released. OPTIONS gave way to THEMES (`Settings::wallpaper`), FRIENDS is new (the user's wish). CHEATS became TRAINER (`Screen::Trainer`), which draws `trainer::entries()`.
- `src/companions.rs` — the friends: everybody of `Hero::ALL` who is not played (Eric or Franky is gone while an `Actor` with their `Role::Friend` is on stage); Binnibon and Gomez are from Miami Traffic 3 (`../Miami Traffic 3/`; models from `tools/make_friends.py`, voices in `audio/voices/friends`). Not `Ped`s: own `Companion` and `Ways`. Their shots (`Shot::by_friend`) hit only who `attacks` the player and are never the player's crime; enemy bullets, blasts and cars hurt them. They come through doors one after another (`at_their_side`; unless `Companions::wait_outside`). `Arms` (saved as `friend_guns`): their own gun, the player's favourite (`notice_shot`, from `WeaponState::fired`), or a given one until it is empty. `Crime::has_help` makes `Crime::hurt` leave the player `is_down` for `DOWN_STEPS` instead of dead; `alive()` is false then, so anything that ends with death must ask `is_down` too. `plan_rescue` picks who helps. Steering ignores the other friends and `step` pushes them apart, or they swerve around each other all the time; `Companion::face` limits every turn. Too far behind, or stuck, they turn up near the player. `Friend::contacts` lists the hero who is played last, locked.
- `src/aim.rs` (the user's wish; the original's police never miss) — how far a shot goes past the player: `Marksman::spread` grows with the distance beyond `CLOSE`, more for the gang and townspeople than for the army, and times `CROUCHED`. `npcs::hunt` opens fire within `aim::RANGE`; `stray_shell` is the same for tanks. Enemy bullets pass through `Actor`s, or strays would end missions.
- Crouching (`PlayerState::crouched`; Crimelife 2's `set_crouching`, `set_crouch_walking`, speed 1.98) and the dodge roll (`Roll`, the user's wish): `dodging()` steps let bullets and fists pass, `height()`/`chest()` are lower. `player::roll_over` turns the `Look`s, not the root, so that shadow and camera stay; `Pose::lowest` keeps the figure on the ground. `lowered()` moves camera and muzzle. On a controller clicking the right stick toggles, and aim + jump rolls (`pad::ROLL`).
- `src/tactics.rs` (the user's wish) — how those with guns fight; `npcs::hunt` carries out the `Move` that `Tactics::step` returns. `Act::Cover` (`find_cover`: `behind_cars`, `behind_corners`; `Spot::peek` is where they shoot from), `Act::Flank` (`way_around`, at most a third of a squad), rolls (`player::Roll`, shown by the `Stepped` of `Ped::figure`). `npcs::watch_out` warns them of `Danger`. `choose_foe` picks a `Companion` instead of the player. Clerks have no tactics. `Ped::lies_low` lowers what bullets hit (`LOW`) and halves the reach of blasts (`exposed`).
- Heights of cars: `Vehicle::shape` (`Shape`, 16 pieces from the model), `top(point)`, `blocks(point, z)` for bullets. `Shot::leaning_on` / `passes_over`: who stands right behind a car shoots over it. The player stands on cars with `has_deck()`: `player::bars` (what is in the way), `stand_on_cars`, `Deck`, and `ride_along` after `move_vehicles`; ask `PlayerState::on_deck()`, as `z` is above 0 there.
- Being run over: `player::run_down` throws the player (`KNOCK_*`), `traffic.rs` lets drivers react late (`REACTION`) and the police charge from `RUNS_DOWN` stars.
- `src/trainer.rs` — `trainer::unlocked`: Torina City, or all `MISSIONS` done; always a page of the phone, also at the wheel and on the ground, where the rest of the phone stays shut (`Hands::may_have_trainer`); opened by `` ` `` / `NUM *` unless bound in the settings. `LINES` and `entries()` are its rows: `SPAWNABLE` vehicles (`spawn_spot`, `Summoned`, at most `MOST_SUMMONED`), `PlayerState::flying` (outdoors only, `player::fly`), `Clock::stopped`, `Crime::god` / `set_wanted`, `WeaponState::arm_fully`, teleport within the town. SPAWN PED makes `Ped`s with `Ped::trained` (`src/npcs/trained.rs`): `Mind::Companion` (`accompany`; the player's fists, bullets and steps pass them), `Mind::Own` (a normal `Ped`), `Mind::Blank` (`stand_there`). Nothing a companion does, and nothing done to a blank one, is a crime or scares anybody; `is_officer` is false for both, `populate` does not count any of them, and at most `MOST_PEOPLE` stay. Flying is `player::fly` with `Flight` (eased speed, lean, bank) and `fly_limbs`.
- Mods (`src/mods.rs`, player docs in `MODDING.md`, example in `examples/mods/hello`): folders in `progress::data_file("mods")`, A to Z, the first wins; `disabled.txt` lists those turned off; `installed()` is read once (empty in tests). `ModReader` is Bevy's default asset source, trying each mod's `assets/` before the game's. **Read game files with `modelfmt::asset(path)`, never `asset_root().join(..)`**, so mods can replace them (collision masks deliberately excepted). `load_model_cache` adds mods' models. `tuning.toml` multiplies `Handling` (`Handling::tuned`) per `VehicleSpec::named` (the trainer's labels); `tune_vehicles` swaps `Vehicle::spec` on spawn. Settings > Mods is `menu::Page::Mods`.
- `src/scripting.rs` — mods' `main.rhai` (Rhai, `sync`): a sandboxed `Engine` (no modules, no `eval`, `OPERATIONS` per call); a script that fails is turned off (`report_trouble`, shown on the Mods page). `run_scripts` builds a `View`, calls `on_new_game` / `on_start` (when `progress::Began` changes), `on_key`, `on_enter_vehicle` / `on_exit_vehicle`, `on_wasted`, `on_step`, then `Game::apply` writes back the changes and `Order`s. Messages use `Notices::message`. A new script function goes in `engine()` and in `MODDING.md`.
- Snow (`Clock::snowing`, 25 to 29 December, fixed at start-up; `CL3_SNOW=1` / `CL3_SNOW=0` force it): flakes in `clock.rs`, and what the original changes with them: Santa hats on `pedman1`, `pedman2`, `pedwoman`, `pedwomanfat1` (`npcs::outfit`; not the police or the gang), the sky `background1952`, `tex_tree2_christmas`. Snow on the ground is an addition the user asked for: `src/winter.rs` swaps outdoor pictures for `assets/textures/snow/<same name>.png`, made by `tools/make_snow.py` (run it again after `make_torina.py`). `Drawing::build` takes `snowing`, false for rooms.
- `src/pickups.rs` — CL2's `healthpak`, `want_star` and `cre_star` (every 3000 steps a new star where none is); `places.tsv` rows `health`, `star`, `starmaker`. `Crime::lose_star` leaves the police nerves in the middle of the stars that are left. `setup_seaside` puts them in Seaside City too, at places of our own (CL3 has none; the user's wish).
- Six stars (`crime::MAYHEM`, `Crime::rampage`; not in the original, the user's wish): never wear off, and only death or `escape.rs` ends them (`lose_star` and `pardon` do nothing; the trainer and mods may). `npcs::run_riot` gives the West Gang its grudge, keeps townspeople in panic and picks the single `Man` who fights back (`Rampage`; replaced unless the player killed him); `npcs::in_mayhem` decides who is about. In `traffic.rs` townspeople drive at `PANIC_SPEED` and leave their car when a manned tank is near (`TANK_SCARE`); only `passing` cars, never those of missions or races.
- `src/paths.rs` (the user's wish; the original has only `mp_potential_step`) — how people on foot get around. `Ways` is one map of ways to the player's trail for all hunters (Dijkstra, `PACE` squares a step so that nothing stutters), `Waypoint` the next piece for one of them, `Around` what is in the way: walls, cars, and other people, who keep `BODIES` apart. Strollers and people in panic turn in `npcs::look_ahead`. `blocked_at` looks at eight points only and misses thin fence ends: use `no_room`. `CollisionWorld` asks only the pieces of its `PieceIndex` square.
- `src/squads.rs` (the user's wish; in the original everybody comes alone) — `Squad::Law` (police and FBI), `Army` and `Gang` turn up side by side, wait for who is behind (`AHEAD`), and each has its own `Ways`, in which the squares on the ways of the squads before it are dear. `Ways::boxed` says nobody gets to the player on foot; then cars ram (`Autopilot::back`, `rammed`). Traffic passes standing cars beside its lane (`traffic::past`).
- `src/holdup.rs` (the user's wish) — shops and the bowling alley at six stars. `hold_up` hides the room's actors and puts `Ped`s in their place (`StandsFor`), so that all weapons work on them. `Place::start_feud` (friends taken into Weapon-Nation, `Question::BringFriends`) makes the dealer fight without any star (`rant`, `companions::retort`). `open_season` is the run condition for weapons and people in town *or* in such a room; traffic and wrecks stay `in_town`. Voices: `tools/convert_sounds.sh crazy`.
- `src/mayhem.rs` (the user's wish) — the side mission Gang Mayhem: `ARENAS`, `STAGES`, the ladder of `GUNS`, `GOODY_WAVES`. The player's weapons are put aside and come back however it ends, also after death (`wasted.rs` empties them first). `Zone` is the blue box: it moves along a `Ways` route to the next of the arena's `stops` (`moves_on`). While a fight goes on there is a `Crime::set_truce`: no stars at all; do not call `forget()` in every step instead, that made the stars flicker. Pictures: `tools/make_mayhem.py`.
- `Notices::answer` shows a message at once; `Notices::message` waits behind the others.
- `src/escape.rs` (the user's wish, not in the original) — who sees the player, and what comes of it if nobody does. One to five stars: `STAR_STEPS` unseen take one star; new clothes from the wardrobe clear all if nobody saw the player go in (`Visit`) or come out (`DISGUISE_STEPS`). Six stars: only `DARK_STEPS` in a place that is `unlit` while it is `VERY_DARK`, on foot. While `Escape::lost`, everybody who hunts goes to `Escape::trail`, not to the player, and holds fire, and once `cold` (`ALARM_STEPS` after the last crime) `populate` and `renew_traffic` send no more of them (otherwise they turn up around the player and find them by accident).
- `src/jobs.rs` — side jobs with per-town data (`Work`: races, addresses, garage, hospital); Torina adds the ambulance job. A save is in one town, so `races`/`thefts` count for that town.
- `src/beacons.rs` — the glowing cylinders (bright at the bottom, as `d3d_draw_cylinder` maps them) and what turns in them: mission letters, and the FOR SALE sign (`Glow::ForSale`, `BUYhouse1`/`BUYhouse2`) at houses not yet bought.
- Bikes: `vehicles::bike_lean` turns body and wheels together about the ground (the original tilts the wheels less than the body, which put them through the frame). `Vehicle::rider` is the townsperson who rides it and gets out when it is taken; `vehicles::Stranger` shows them in their own clothes on the bike-sitting models.
- Bike crash: `vehicles::Spill` (sent by `move_vehicles` and `npcs::run_over`), `vehicles::spill_rider`, and the tumble in `player.rs`.
- `src/menu.rs` — the pause menu's MAIN MENU (just above QUIT) starts the game again with `CL3_MAIN_MENU=1`, which opens the main menu instead of the splash.

Crimelife 2's assets (`assets/torina/`, `cl2_*`, `fk_*`, `torina_*`, `audio/sheepway/`) are generated; change `tools/crimelife2/make_sheepway.py` (Sheepway 3D: levels, shapes, title, sounds and music; run by `make_torina.py`), `tools/crimelife2/make_torina.py`, `make_rooms.py` (interiors, pins, ball, arrow), `make_flamethrower.py` (flamethrower models, flames, HUD icon; `make_torina.py` runs it, as it clears all `cl2_*` pictures first), `make_vehicles.py` and `make_pickups.py` (both run by `make_torina.py`), `make_arrival.py` (bus, bag, caption, bus sounds, and the music `introsnd`: a MIDI file played through `../gm.sf2` with the system's `libfluidsynth.so.3`, saved as `assets/audio/torina_intro.ogg`) and `make_franky.py`, not the files.

Assets are in `assets/`: `room399.tsv`, `world_defs.tsv`, `collisions.tsv`, `models/*.mod`, `textures/`, `audio/`.

## Build and run

Use the project script; it creates an ALSA pkg-config shim required by `alsa-sys` and then runs offline:

```bash
cd "/home/alexpoole/AI/Crimelife 3 project/crimelife3-rust"
./scripts/run_game.sh
```

The script creates `/tmp/cl3-alsa`. After that shim exists, use:

```bash
PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig cargo check --offline
PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig cargo build --offline
```

If `alsa-sys` fails with "Package alsa was not found", run `./scripts/run_game.sh` once to recreate the shim. Do not switch to network builds; this project is built offline.

Deterministic screenshot run (after building):

```bash
DISPLAY=:0 WINIT_UNIX_BACKEND=x11 \
  LD_LIBRARY_PATH=/tmp/cl3-alsa/lib \
  CL3_FREEZE=1 CL3_SHOT=/tmp/opencode/shot.png \
  ./target/debug/crimelife-rebuilt
```

Useful debug env vars:

- `CL3_FREEZE=1` — disables player input, pedestrian motion, pickup spin, and mission-marker animation for repeatable screenshots. At present the picture stays black: the fade-in (`Place::fade`) and the intro's first stage are frozen too.
- `CL3_SHOT=/path.png` — saves a screenshot automatically at frame 180.
- `CL3_DIR=<degrees>` — overrides the player's initial facing.
- `CL3_HERO=Franky` (or `Binnibon`, `Gomez`), `CL3_CITY="Torina City"` — who and where, for runs without the menu.
- `CL3_INTRO=1` — plays the intro in screenshot runs too; with `CL3_SHOT_AGAIN=1` the screenshot is taken again every 180 frames.

`cargo test --offline` runs the tests. Beyond them, the practical verification loop is: `cargo check` → deterministic screenshot run → compare against original screenshots/reference frames. F12 also saves a screenshot.

## Coordinate, scale, and timing conventions

These are easy to get subtly wrong:

- GameMaker world: `+x` east, `+y` south, `+z` up.
- Bevy world: `+x` east, `+y` up, `+z` south.
- Conversion: `gm_to_bevy([x, y, z]) = Vec3(x, z, y)`.
- GameMaker direction: `0` = east (`+x`), `90` = north (`-y`), `180` = west, `270` = south (`+y`); `physics::direction_vector` gives `(cos, -sin)`. Spawn headings, race starts and parked cars all use this.
- Bevy yaw used by this project: forward is `(cos, -sin)`, so a GM direction maps to Bevy yaw `-direction` (or `360 - direction`). Do not pass a raw GM direction into `Quat::from_rotation_y`.
- Original room runs at **30 steps/second**. Convert GM pixels/step to Bevy units/second with `×30`, and per-step accelerations with `×900` when integrating by delta time.
- GameMaker transform stacks are cumulative: the last `d3d_transform_add_*` is outermost. Model draw offsets are innermost and are multiplied by the model scale.
- `.mod` UVs are already in the expected orientation; **do not V-flip them**. Textures use nearest filtering and are usually unlit with backface culling disabled.
- `d3d_draw_wall` puts a picture's top row at `z1`, the lower edge, so pictures made for walls standing on the ground are stored upside down (fire, the flamethrower's jet, splashes, the helicopter's skids). Show them with `Library::standing_picture` / `standing_wall`, not `picture` / a plain `Rectangle`.
- `d3d_set_hidden(false)` shells (a black copy a little larger, drawn before the shape, as outlines of the sheep, Sheepway's vehicles, pens and trees) carry `gml.OUTLINE` (16) in their look's mode; `torina::Look::material` gives them `Library::outline` (front faces culled) and `Part::facing_out` turns their triangles outward, as Game Maker's shapes and models do not all wind the same way.
- Vehicle wheel anchor offsets are defined in a frame rotated by GM `lDirection + 90`, not by the body yaw. This is a common source of wheels sitting outside the car.

## Original game is the source of truth

Before changing gameplay behavior, inspect the original object/script logic:

```bash
cd "/home/alexpoole/AI/Crimelife 3 project"

# Regenerate readable decompiled object/script/room text
./OpenGMK-master/target/release/dump \
  "Crimelife-3_classic (original)/Crimelife3.exe" /tmp/opencode/clref2

# Inspect one raw event exactly as GameMaker stored it
./OpenGMK-master/target/release/rawdump \
  "Crimelife-3_classic (original)/Crimelife3.exe" <object_id> <event> <subevent>
```

Event numbers that are usually needed:

- `0 0` — Create
- `3 0` — Step
- `3 1` / `3 2` — Begin Step / End Step
- `4 <id>` — collision with object `<id>`
- `7 7` — animation end
- `8 0` — Draw

The decompiled text sometimes inlines the body of a custom DnD/code action. The real arguments are in the raw `PARAMS` line. Do not infer conditions from the inlined body alone; use `rawdump`.

Important collision object IDs:

- `2` = `cam_par` (player)
- `14` = `col_par` (solid map geometry)
- `25` = `stoped_car_par` (parked/stopped cars)
- `2845` = `ped_car_par` (moving traffic cars)
- Room 399 is the city room used by the reconstruction.

## High-value gameplay gotchas

### Map and collision

- Collision is authored as 256×256 masks per map piece, scaled to 1152-unit collision tiles, with the mask spawned at `(piece.x - 576, piece.y - 576)`.
- Never add hand-made invisible walls. If movement is blocked, fix the mask/chunk alignment or the collision query, not the player path.
- Collision masks use a keyed green floor color plus darker green anti-aliased edges to mean "free"; near-black building pixels are solid.
- `room399.tsv` contains object positions only. Model names, scales, rotations, and draw order live in `world_defs.tsv`; collision GIF names live in `collisions.tsv`.

### Vehicles and traffic

- Ambient traffic has two distinct classes:
  - parked/scenery cars from generators `7458`–`7461` (parent `25`)
  - moving traffic from markers `2844`, `2846`, `2847`, `2848`, which spawn helpers `7215`/`7216` that then create a car from the wanted-level roster (parent `2845`)
- Do not use `scrCarStep` for ambient traffic. That is player-car physics, not the traffic controller.
- Follow the original per-object spawn timers, player-distance gates, occupancy checks, headings, speed limits, stop timers, and despawn rules. Ambient cars and player cars are not interchangeable behaviorally.
- A vehicle being driven by the player must be excluded from traffic AI; traffic movement must not fight `vehicle_control`.
- Fixed room vehicles, the starter Mustang, mission vehicles, tank, and stolen/entered cars must keep working when traffic is changed.

### Pedestrians

- Pedestrians use a hierarchical `pedman1` rig. Limbs must stay connected and follow the original decompiled joint behavior; do not render free-floating limb meshes.
- Pedestrian animation state lives on the root and is exported to limbs through `PedFrames`, so limb rendering stays separate from movement.
- Pedestrians should walk on sidewalks where the original does. Do not replace this with arbitrary wander AI.

### Rendering and assets

- Original extracted textures/models/sounds are the visual and audio source of truth.
- Use original sprite origins and transforms. Do not "clean up" proportions, wheel positions, camera offsets, or animation poses to look more modern.
- Keep rendering unlit/nearest-filtered and visually close to the old look unless the original itself requires otherwise.

## Current plan / priorities

1. Finish the exact traffic/vehicle rewrite: marker and generator spawners, parked vs moving behavior, headings, collisions, stop timers, 900-unit despawn, stolen-car handling, and wheel placement.
2. Finish held-weapon and full-body targeting transforms so guns sit and animate like the original.
3. Validate and correct the pedestrian rig, sidewalk paths, and animation against the decompiled `pedman1` behavior.
4. Re-audit map chunk collision/rotation, especially chunks whose visual mesh and mask disagree.
5. Complete mission/weapon/audio/HUD parity and run an end-to-end playthrough against reference screenshots and video.

A change is not "done" just because it compiles. It is done when the deterministic screenshot and behavior match the original reference.

## Working rules

- Prefer evidence from the original executable/decompilation over intuition or generic game-dev patterns.
- Keep fidelity fixes small and verifiable; avoid broad rewrites that make it hard to compare against the original.
- Preserve existing working systems while changing one subsystem at a time.
- Keep `target/` untracked (already in `.gitignore`).
- The original Crimelife 3 assets are copyrighted. This is a local fan preservation/remaster effort; do not publish extracted assets without permission.
