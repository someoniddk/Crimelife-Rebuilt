<div align="center">

![Crimelife: Rebuilt](docs/logo.png)

**Crimelife 3 and Crimelife 2, two forgotten GameMaker games, rebuilt in Rust.**

</div>

Crimelife 3 is an open-world crime game by **Sakis25 Games**, made in GameMaker
between 2008 and 2013. Its engine is outdated now, and on modern Linux machines
the sound glitches badly. **Crimelife: Rebuilt** remakes the game's engine with Rust and
[Bevy](https://bevyengine.org), for education and preservation, and brings
Crimelife 2's town, **Torina City**, into the same game.

It is a port, not a remake: the town, missions, driving and weapons follow the
original game's own code. Where the two disagree, the original wins.

> [!NOTE]
> **This project uses AI.** Much of the Rust code was written with AI tools
> (GPT and Claude), the shop and street voices were made with ElevenLabs, and the main menu
> theme was made with Suno. The original game, with its town, story and art, was
> made by Sakis25 Games.
> If AI-assisted projects aren't your thing, that's fine: feel free to ignore
> this one.

![The town](docs/town.png)

| Main menu | Riding the street bike |
| --- | --- |
| ![Main menu](docs/menu.png) | ![Street bike](docs/bike.png) |

### Torina City, from Crimelife 2

Pick Torina City when you start a new game. The bus drops you off at your new
house, and the whole town of Crimelife 2 is there to explore.

| Your house, after the bus ride | The bowling alley |
| --- | --- |
| ![Torina City: the house by the museum](docs/torina_home.jpg) | ![Torina City: the bowling alley](docs/torina_bowling.jpg) |

| Crimelife 2's traffic | The helicopter by the helipad |
| --- | --- |
| ![Torina City: a street with a school bus](docs/torina_street.jpg) | ![Torina City: the helicopter](docs/torina_helicopter.jpg) |

| The pier and the jet ski | Inside the bowling alley |
| --- | --- |
| ![Torina City: the pier](docs/torina_pier.jpg) | ![Torina City: inside the bowling alley](docs/torina_alley.jpg) |

| The cinema, which plays your videos | Sheepway 3D, on the cinema's arcade machine |
| --- | --- |
| ![Torina City: the cinema](docs/torina_cinema.jpg) | ![Sheepway 3D](docs/torina_sheepway.jpg) |

### New in the rebuilt version

None of this was in the original games, or not like this.

| The vacation island, far out at sea | Its helicopter |
| --- | --- |
| ![The dock of the vacation island with jet skis](docs/new_island.jpg) | ![The helicopter on the island's helipad](docs/new_helicopter.jpg) |

| Cars blow up into their own wrecks, and the driver comes out | Drifting, with tyre smoke and skid marks |
| --- | --- |
| ![A taxi thrown up by an explosion](docs/new_wreck.jpg) | ![A yellow Mustang drifting in the snow](docs/new_drift.jpg) |

| The wardrobe, where you can turn around | Gore and the number of people, in the settings |
| --- | --- |
| ![Eric in the wardrobe](docs/new_wardrobe.jpg) | ![The graphics settings](docs/new_settings.jpg) |

| Six stars, with five times as many people | A helicopter flown into a house |
| --- | --- |
| ![Police, army and West Gang all after the player](docs/new_six_stars.jpg) | ![The helicopter blows up and the player falls](docs/new_crash.jpg) |

| Gang Mayhem: the first wave comes with fists | At six stars, Weapon-Nation's dealer turns on you |
| --- | --- |
| ![Two West Gang men attack at the train station](docs/new_mayhem.jpg) | ![The dealer aims an AK at Franky in his shop](docs/new_dealer.jpg) |

| At six stars you bowl for free, until the police come | Ambulances parked the right way round |
| --- | --- |
| ![The police end the bowling game](docs/new_bowling.jpg) | ![Three ambulances at the hospital of Seaside City](docs/new_ambulances.jpg) |

| In Gang Mayhem a blue box moves through town: stay in it | Friends help you up before you are wasted |
| --- | --- |
| ![Eric walks with the blue box to the next wave](docs/new_box.jpg) | ![Binnibon kneels beside Eric, who is down](docs/new_revive.jpg) |

| Bring your friends to Weapon-Nation, and its dealer shoots | The race flag and the spinning floppy are back |
| --- | --- |
| ![The dealer fires at the player and three friends](docs/new_feud.jpg) | ![The flag over a race and the floppy where you save](docs/new_icons.jpg) |

| Roll out of the way of bullets | Crouch: slower, but harder to hit |
| --- | --- |
| ![Eric rolls away from the shots of the police](docs/new_roll.jpg) | ![Franky crouches and aims at the police](docs/new_crouch.jpg) |

| They take cover behind cars and shoot over them | They dive out of the way of rockets |
| --- | --- |
| ![Officers and soldiers behind a yellow car, two of them crouching](docs/new_cover.jpg) | ![Soldiers roll aside as a rocket flies past](docs/new_enemies_roll.jpg) |

| Jump onto cars, and shoot or ride from the roof | They shoot at your friends, too |
| --- | --- |
| ![Eric stands on the roof of a car and aims](docs/new_car_roof.jpg) | ![The West Gang goes for Binnibon and Gomez](docs/new_friends_shot_at.jpg) |

| The trainer is a page of the Horizon phone | Spawn companions who fight for you |
| --- | --- |
| ![The trainer on the phone, with a cop just spawned](docs/new_trainer.jpg) | ![Five spawned companions against the West Gang](docs/new_companions.jpg) |

| Fly over the town, faster with both fists ahead | In a fist fight they circle you and take turns |
| --- | --- |
| ![Eric flies past the houses](docs/new_fly.jpg) | ![One man kicks Eric while three wait around him](docs/new_ring.jpg) |

| The Horizon phone is back | Friends you can call: Binnibon and Gomez |
| --- | --- |
| ![The Horizon phone with its nine icons](docs/new_phone.jpg) | ![Eric with both friends, and the phone's list of friends](docs/new_friends.jpg) |

| They fight whoever is after you | Cars really run you over |
| --- | --- |
| ![Binnibon and Gomez shoot at the police](docs/new_friends_fight.jpg) | ![A police car throws Franky into the air](docs/new_rammed.jpg) |

| Whoever dies goes limp and falls by real physics | Cars send them flying |
| --- | --- |
| ![People lie on the street of Torina City, some across each other](docs/new_ragdolls.jpg) | ![A Mustang has thrown people into the air](docs/new_ragdoll_car.jpg) |

| You go limp too, and get up again | So do your friends, until somebody helps them |
| --- | --- |
| ![A yellow Mustang has thrown Eric into the air](docs/new_player_ragdoll.jpg) | ![Franky kneels beside Binnibon, who is down](docs/new_friend_down.jpg) |

| The performance settings |
| --- |
| ![The page of performance settings](docs/new_performance.jpg) |

<details>
<summary>The new gore (bloody picture; you can turn it off in the settings)</summary>

![A shotgun blast on the beach](docs/new_gore.jpg)

</details>

## What's in the game

- **The original town**, with traffic, pedestrians and buildings you can enter:
  Burgers World, Weapon-Nation, @NLINEspot and your homes
- **Driving** with the original's car physics and body tilt, plus bikes that wheelie
- **Eleven weapons**, including the grappling gun and Crimelife 2's
  flamethrower, and a **tank** with a working cannon. A gun you already have
  that you pick up only adds ammo; it does not take the place of the one in
  your hand
- **Fists**: with no weapon in your hand you punch left, punch right and kick.
  Some men hit back. A group does not hit all at once: they circle you with
  their guard up and come at you in turns, one at a time, or two if they are
  five or more. Hit the one who attacks and he loses his turn
- **Police** with wanted levels, and a West Gang on the streets that leaves you alone until you attack them
- **Eight story missions**, all optional, plus races, taxi rides and other side jobs
- **A golden finish**: a completed mission slams its banner onto the screen, and
  the reward counts up while the town goes quiet for the jingle
- **Achievements** with the original pop-up and sound
- **Day, night and weather**, a minimap and a full town map
- **Five save slots**, plus an autosave

### New in this version

- **Two characters**: play as Eric or as Franky, who now looks like the player of
  Crimelife 2. With Franky the friends swap roles in the missions
- **Two towns**: Seaside City from Crimelife 3 and **Torina City** from
  Crimelife 2. Torina City is a sandbox without story missions. It has streets,
  traffic, police, cars and guns. Your house is the one by the museum where the
  bus drops you off (save by the bed). The other house, near the cinema, is for
  sale for $9700. You can also visit the art gallery, the cinema, the bowling
  alley, where a game costs $50 and a strike pays $100, and Weapon-Nation, which
  is the shop of Seaside City. Its side jobs are five races, taxi driver, firefighter, a garage
  that buys stolen cars, and paramedic: take patients to the hospital in the
  ambulance before time runs out. Torina City has no Burgers World or other shops
- **Crimelife 2's own vehicles** in Torina City, parked and in the traffic: the
  Buick, BMW, Kia Rio, H2, Mustang, taxi, pickup, box truck, ambulance, police
  car with its light bar, school bus, bus, forklift and the chopper, which
  people ride as they do Crimelife 3's bikes. The boats and the helicopter of
  Crimelife 2 are not in the game
- **Crimelife 2's pick-ups** in both towns: health packs, which heal you if you
  are hurt, and stars, which take one star of your wanted level away. In each
  town two places put a new star out again and again; you can take them in a car too
- **The sea of Seaside City**, as in Crimelife 3: walk into it and you swim
  (`Shift` swims faster, guns stay put away). The jet ski floats off the west
  beach; swim or walk up to it and press `E`. A car or bike driven into the
  sea sinks and is lost, and you come up swimming. The waves and the surf on
  the beaches move again
- **The sea of Torina City** works the same way: swim off the beach or the
  pier, and a jet ski waits beside the pier. People in town stay on dry land
- **Crimelife 3's helicopter**, which the original has but never puts in the
  game: in Torina City one stands near home, in Seaside City on the vacation
  island. Press `E` and it lifts off by
  itself; `W`/`S` fly forward and back, `A`/`D` turn, `Space` climbs and
  `Left Ctrl` descends. You get out only once it has landed. Flown low, it hits
  walls; above a building, it flies over. Its rotor turns round and round,
  blurs into a disc at full speed and slows to a stop after landing. The skids
  stand under it the right way up, and the rotor stays on its mast when the
  helicopter tilts
- **Wrecks of their own**: whatever blows up, car, tank, bike, boat or
  helicopter, leaves its own burnt shell (the original always shows the same
  car). As in Crimelife 3 the blast throws it up a little, off in a random
  direction, and it burns where it lands. Bikes come to lie on their sides, a
  helicopter falls from where it was hit, and what lands in the sea sinks.
- **Dust and skid marks** of Crimelife 2: wheels raise clouds of sand, hard
  turns and the handbrake leave marks that wear off. New are the smoke of
  sliding tyres, earth from torn up grass, snow, and the dust under a
  helicopter.
- **More blood**: every hit throws drops, which leave spots where they come
  down; the wounded leave a trail, and pools are bigger. So does the player.
- **Gore**: bullets leave blood on the body right where they hit, and fists leave
  purple bruises. The shotgun, the sniper rifle and the AK tear off heads, arms
  and legs; an explosion makes one limb vanish and sets the rest on fire.
  Too much? Under Settings, Graphics, `Gore and blood` can be set to `Classic`
  (as in the original) or `No blood`.
- **Ragdolls**: the knees give way as before, then the body goes limp and falls by
  the laws of physics: against walls, over tables, onto cars and onto each other.
  Cars push them along. You go limp too when a car hits you, when you are thrown
  off a bike, fall from the sky or lose all your health, and get up over hands and
  knees; so do your friends when they go down. Prefer the original's way? Turn
  `Ragdolls` off under Settings, Graphics.
- **Performance settings**: a page of their own for slower computers. Take a preset
  (`Low`, `Medium`, `High`), or choose the 3D resolution (menus and text stay
  sharp), view distance, smooth edges, rain and snow, how many ragdolls move at
  once, an FPS limit and vertical sync yourself. `3D resolution` and
  `Smooth edges` help the most.
- **Combat music**: at six stars the radio goes dead, and its third track plays
  until you have shaken them off.
- **Helicopter crashes**: flown fast into a building, the helicopter blows up at
  once and you fall to the ground. From full health you live, unless you were
  very high up. Slower, it only takes a dent.
- **Drivers do not vanish**: whoever is at the wheel of a car that blows up is
  thrown out in flames, or gets out burning and drops dead.
- **A real wardrobe**: the screen fades out and in, and you stand in front of the
  camera. Turn around with `Q` / `E`, the mouse or the right stick.
- **More people**: Settings, Graphics, `People and cops on foot` goes from half
  to five times the original's number. The default is the original's.
- **Shouting police and West Gang**: officers yell while they chase you, and the
  gang greets you, warns you and curses you, each in their own voice.
- **The vacation island**, far out in the sea west of Seaside City (new, in
  neither original). People on holiday lie on the beach, stroll about and stand
  at the bar, and four jet skis float at the dock. Seaside's helicopter stands on
  its helipad: take the jet ski from the west coast and ride straight west for
  about half a minute. The map (`M`) shows it. Leave the helicopter far away and
  it returns to the island. It never snows there
- **Snow at Christmas**: from the 25th to the 29th of December it snows, as in
  Crimelife 3, with Santa hats on the townspeople and decorated trees. Here the
  snow also lies on the ground, in both towns
- **The Horizon phone** from Crimelife 3: map, trophies, camera, trainer, web, help
  and quit, plus wallpapers and friends (see [The Horizon phone](#the-horizon-phone))
- **Friends to call**: Dominic Binnibon and Jango Gomez of Miami Traffic 3, and
  Eric or Franky, whichever you do not play. They follow you, ride in your car,
  come into buildings and shoot at whoever is after you. Some of them also join
  in when you shoot at people. Give them your gun, or
  use one gun a lot and they get the same. If you go down they help you up.
  Eric can wear their shirts and trousers, too
- **Weapon-Nation's dealer hates your friends**: take them into his shop and he
  tells you what he thinks of them, then shoots. Or let them wait outside
- **Cars that hit you**: a fast one throws you through the air, and you get up
  again. From two stars on the police run you down on purpose
- **A trainer**: TRAINER on the phone, `` ` `` (the key under Esc) or numpad `*`.
  Spawn vehicles and people, fly, and more.
  Open from the start in Torina City, and in Seaside City once all eight missions
  are done (see [The trainer](#the-trainer))
- **Mods**: replace pictures, sounds and models, tune the vehicles, and write
  scripts. Turn them on and off under Settings > Mods (see [Mods](#mods))
- **The cinema shows your videos**: walk into the marker in front of the
  screen in Torina City's cinema. Pick one of your own videos or paste a link
  (see [The cinema](#the-cinema)). It works with a controller too
- **Sheepway 3D**, Crimelife 2's arcade game, on the machine in the cinema:
  steer a sheep across the traffic into its pens, four levels, with a table of
  high scores (see [Sheepway 3D](#sheepway-3d))
- **Weapon-Nation's dealer**: step up to his counter and he lists everything
  he sells, with what he says about each
- **Crimelife 2's flamethrower**: the dealer sells it for $3000 with 300
  fuel. It roars while you fire it. Flames and Molotovs set people on fire:
  they turn black, run off burning and crackling, fall and burn out, as in the
  original. The flames point up, as they should; the original's pictures are
  stored upside down for the way it draws them
- **Bowling** is played inside a copy of the alley, so its walls, signs and
  other lanes stay around you. Friends you bring wait in the hall until you
  are done
- Ride a bike into a wall too fast and you fly over the handlebars, as in the
  original. You land on the far side of anything low, lie there for a moment and get up
- **Main menu** in the pause menu, just above QUIT, to start over or change towns
- People are solid: you walk around them instead of through them
- A cutscene at the start: a taxi in Seaside City, and in Torina City the bus of
  Crimelife 2's own intro, with its own music, which drops you off at your house
  with your bag
- Houses for sale have the original's white glow with a turning FOR SALE sign
- Bikes lean in one piece, wheels and all, and the people riding past are
  townspeople instead of copies of you
- A darker "wasted" scene
- Controller support: DualSense, Xbox and Joy-Con
- Settings for controls, graphics, performance and sound
- A car radio you can tune, with your own music if you like
- Tanks crush cars, and the army's tanks shoot at you at five stars
- **Six stars**: keep killing at five, and the whole town is at war with you. The
  police, the army and the West Gang never stop hunting you, people panic, drivers
  race off and leave their cars when they see a tank, and one brave man fights
  back. No star, paint job, mission or new outfit helps. The only way out alive
  is to get out of your car and hide in a very dark place at night (about nine
  to three), far from streets and lamps, for 20 seconds. If they come too close
  they find you again, and a shot brings them back
- **Gang Mayhem**: fight off waves of the West Gang in Seaside City, at the
  train station, the basketball court or your dad's old truck (orange markers).
  Both sides begin with fists; each wave unlocks a better gun for you, and the
  gang's guns get better too. Every five waves bring health and armor. Survive
  10, then 30, 50 and 100 waves for $2000, $8000, $15,000 and $40,000; after
  that you can play without end. Your own weapons are put aside meanwhile.
  You have to stay inside a box of blue light, which moves on to another place
  every few waves; outside of it you have ten seconds to come back. The police
  keep out of it
- **Distance counts**: police, soldiers, the West Gang and townspeople hit you
  from close by, but the further away they are, the more they miss. They open
  fire from further off than before. Tank shells stray from afar as well
- **Crouching** from Crimelife 2: you move slowly, but are harder to hit
- **Dodge rolls**: for most of a roll no bullet and no fist hits you. Fire, cars
  and explosions still do
- **Cover and flanking**: police, soldiers, the West Gang and armed townspeople
  crouch behind parked cars and corners, get up to shoot over the car or step
  out beside it, and go down again. Some of them run around to your side
  meanwhile. Shoot their car until it blows up, or go around it yourself
- **They fear rockets**: point a rocket launcher at them and they look for cover;
  fire it, or throw a grenade, and many roll away like you do. Soldiers are
  quicker than gangsters, and not everybody sees it in time
- **Your friends are targets**: some go for the friends you called, more so if
  those are closer or have shot at them
- **Cars as they are**: bullets fly over a bonnet and stop at the cabin, so
  crouching behind a car works for you as well, and you can shoot over the one
  you stand behind. Jump onto the bonnet or the roof, walk about up there, fight
  from it or ride along when somebody drives off
- **Hunted by squads**: police and FBI, the army and the West Gang each move as a
  group, wait for each other and come by different streets. If you block the
  street, their cars ram their way through or go around, and other traffic drives
  around cars that are in the way
- **More to be wanted for**: a cop who sees you steal a car gives you a star, and
  so does wrecking street lights and phone booths (the first one, then every third, up to three stars)
- **Six stars indoors**: you can fight inside buildings. Weapon-Nation's dealer
  betrays you and shoots; kill him, and his music sinks and dies and all his
  weapons are free. Burgers World and @NLINEspot hand over their cash, and
  sometimes there is more if you kill them. The bowling alley lets you play for
  free until the police stop you after three games. For the cinema and Sheepway
  3D you have no time
- **Armor** from Crimelife 2, lying about in both towns
- **Getting away** with one to five stars: stay out of sight, and every ten
  seconds one star goes (the first takes 15 seconds more after a crime); the
  stars blink while they have lost you. Or change your outfit at home, which
  clears them all, if no cop sees you go in or recognizes you as you come out
- Light poles in both towns and phone booths that can be knocked over, as in the originals
- A main menu theme, "Livin' the Crime Life"
- Passers-by who talk, complain when you bump into them and shout when guns go off
- Aim a gun at somebody for a few seconds, and they panic and run
- People do not walk through each other, turn before they reach a wall, and the
  police and gangs find their way around buildings, fences and parked cars
- New ambience and shop voices, and a small park across from your house

## Running it

### Test builds

Ready-made builds for **Linux** and **Windows** (64-bit) are on the
[releases page](https://github.com/someoniddk/Crimelife-Rebuilt/releases).
Extract the whole folder and start `crimelife-rebuilt` in it (`crimelife3` in the builds
up to `v1.0.0-test.4`). These are early test
builds, and the game is developed on Linux, so expect more rough edges on Windows.

### From source

On **Linux** you need:

- [Rust](https://rustup.rs), version 1.95 or newer, and a C compiler such as `gcc`
- The ALSA library (`libasound.so.2`) and the udev library (`libudev.so.1`)
- A graphics card with working Vulkan drivers
- X11, or Wayland with XWayland

```bash
git clone https://github.com/someoniddk/Crimelife-Rebuilt.git
cd Crimelife-Rebuilt
cargo fetch               # only once: downloads the libraries
./scripts/run_game.sh
```

The first build takes a while. Later starts are quick.

On **Android** the game is still being set up. How to build the app, and what
does not work yet: [packaging/android/README.md](packaging/android/README.md).

There is also an **experimental VR version for Quest headsets**, played with your own
hands. It is a work in progress:
[packaging/quest/README.md](packaging/quest/README.md).

## Controls

Every key can be changed under **Settings > Controls**.

| On foot | | In a vehicle | |
| --- | --- | --- | --- |
| Walk | `W` `A` `S` `D` | Drive and steer | `W` `A` `S` `D` or arrows |
| Run | `Shift` | Handbrake | `Space` |
| Jump, also onto cars | `Space` | Wheelie (bikes) | `Down` |
| Crouch (hold) | `Left Ctrl` | Helicopter: climb / descend | `Space` / `Left Ctrl` |
| Dodge roll | `C`, or `Space` while crouching | | |
| Shoot / aim | Left / right mouse | Horn | `H` |
| | | Next / previous song | `R` / `T` |
| | | Radio on or off | `G` |

| Everywhere | |
| --- | --- |
| Get in or out | `E` |
| Buy or pay | `F` |
| Horizon phone, or answer a call | `Up` |
| Start or stop a side job | `Q` |
| Town map | `M` |
| Pause menu | `Esc` |
| Screenshot | `F12` |

Weapons: `1` pistol, `2` MK23, `3` shotgun, `4` Uzi, `5` grenade,
`6` grappling gun, `7` Molotov, `8` AK-47, `9` RPG, `-` sniper rifle,
`=` flamethrower, `0` put away. With nothing in your hand, the left mouse button
or trigger punches: three in a row are a left, a right and a kick. In the tank, the left mouse button fires the cannon.

### Controllers

Plug one in or pair it at any time. The game shows the button names of the
controller you are using, and **Settings > Controller** lists them all.

| | Xbox | DualSense | Joy-Con |
| --- | --- | --- | --- |
| Walk, steer / look | Left / right stick | Left / right stick | Left / right stick |
| Run, handbrake | `A` | `Cross` | `B` |
| Jump | `X` | `Square` | `Y` |
| Crouch, get up again | Click right stick | Click right stick | Click right stick |
| Dodge roll | `LT` + `X` | `L2` + `Square` | `ZL` + `Y` |
| Get in or out | `Y` | `Triangle` | `X` |
| Buy or pay | `B` | `Circle` | `A` |
| Shoot, accelerate | `RT` | `R2` | `ZR` |
| Aim, brake and reverse | `LT` | `L2` | `ZL` |
| Change weapon | `LB` `RB` | `L1` `R1` | `L` `R` |
| Wheelie / tank cannon | `LB` / `RB` | `L1` / `R1` | `L` / `R` |
| Horn | Click left stick | Click left stick | Click left stick |
| Next song | `X` | `Square` | `Y` |
| Previous song, radio on / off | D-pad left, down | D-pad left, down | Arrows left, down |
| Phone, side job, put away | D-pad up, right, down | D-pad up, right, down | Arrows up, right, down |
| Town map | `View` | `Create` | `Minus` |
| Pause menu | `Menu` | `Options` | `Plus` |

In the cinema, the "yes" button (`A`, `Cross`, Joy-Con `A`) plays and pauses a
video and the "no" button (`B`, `Circle`, Joy-Con `B`) stops it. In the link
box, `X` (`Square`, Joy-Con `Y`) pastes, "yes" plays and "no" goes back. In
Sheepway 3D the left stick or the D-pad steers, any button starts, "no" quits.

A left and a right Joy-Con work together as one controller, on Linux only for
now. Nintendo's Pro
Controller has the same buttons. Controllers were tested with simulated devices,
not with real ones yet, so reports are welcome.

## The radio

When you get into a vehicle, the song is already past its intro. When it is
over, the next one starts.

### Your own music

Under **Settings > Audio**, press **IMPORT FOLDER** and choose a folder with
music. **Car radio plays** then switches between the music of Crimelife 3, your
own, and both mixed.

- On Android the button is **FIND MUSIC**: it takes all music in the phone's `Music` and
  `Download` folders, and pressed again, one folder after the other.
- It plays `m4a`, `mp3`, `ogg`, `flac` and `wav`, also from folders inside the one you chose.
- The files stay where they are. Nothing is copied or changed, so if you move the
  folder, import it again.
- Opus sound in an `ogg` file and copy-protected files are not supported; the
  radio skips them.

## The cinema

In Torina City's cinema, walk into the marker in front of the screen:

- **MY VIDEOS** lists the videos in your `~/Videos` folder and in a `videos`
  folder next to the game (`mp4`, `mkv`, `webm`, `avi`, `mov` and more).
- **PASTE A LINK** opens a box. Press **CTRL+V** to paste a YouTube link (or a
  link to a video file), or type it, then press **ENTER**. **ESC** goes back.

The lights go down and the video plays on the screen with its sound, at the
music volume. **ENTER** pauses, **F** stops; leaving the hall stops it too, and
the pause menu pauses it.

The game needs the `ffmpeg` program for videos and `yt-dlp` for links. A link
is downloaded first, at 480p at most, into `~/.local/share/crimelife3/videos`.
The file is deleted when the video ends or you stop it, and when the game
starts again after a crash. That folder never holds more than 10 videos.

Controllers work here too; see [Controllers](#controllers).

## Sheepway 3D

The arcade machine in Torina City's cinema plays Crimelife 2's Sheepway 3D, for
free. Stand at it and press `E` (`Y`, `Triangle` or Joy-Con `X`): it asks
**PLAY MINIGAME?**

Steer the sheep with the arrow keys or `W` `A` `S` `D` (left stick or D-pad):
up runs, down backs off, left and right turn. Bring it across the roads into
the four pens on the far side; each is worth 100 points and sends a new sheep.
Cars, taxis and trucks cost one of your three lives, and the sheep's hooves
leave prints after it walks through blood. On the first level a heart turns up
now and then, worth a life.

Fill all four pens to go on to the next level. After the fourth, or the last
life, a good score asks for your name (your hero's is filled in) and the top
ten are shown; then you are back in the cinema. `F` (the "no" button) quits at
any time. The scores are kept in `~/.local/share/crimelife3/sheepway.txt`.

In the original, the game went on into the bowling alley after the fourth
level; here it ends there.

## The Horizon phone

Press `Up` on foot. The arrow keys choose, `Enter` or `Space` opens, `F` goes
back; you can walk on meanwhile. On a controller use the D-pad.

| Icon | What it does |
| --- | --- |
| MAP, TROPHIES, HELP, QUIT | As in Crimelife 3 |
| CAMERA | Takes a photo of the game and keeps it in the folder `photos` beside your saved games |
| TRAINER | [The trainer](#the-trainer), once it is unlocked |
| THEMES | Seven wallpapers: the original five, Miami Traffic, and your last photo |
| WEB | Opens a website in your browser, after asking |
| FRIENDS | Call Binnibon, Gomez, or the hero you do not play; choose them again to send them home. The hero you play is on the list too, but locked |

If a friend goes down, another one helps them once the fight is over, or you do:
walk up and press `E`. If nobody does for 40 seconds they go to hospital, and can
be called again a minute later.

If you go down and a friend is near, you lie there for 12 seconds. They come and
help you up; only if the time runs out you are wasted.

To give a friend the gun you hold, stand close, look at them and press `F` (pay).
They use it until it is empty, or until they are knocked down and drop it. They
take pistols, the Uzi, the shotgun, the AK-47 and the sniper rifle, but nothing
that explodes or burns.

## The trainer

In Seaside City it is locked until all eight missions are done; in Torina City it
is open. Choose TRAINER on the phone, or press `` ` `` (the key under Esc) or
numpad `*` to go straight to it; the same key closes it, and `F` goes back. Up
and down choose a row, left and right change its value, `Enter` does it. The
town goes on while you use it, as with the rest of the phone. The key also works
at the wheel, where you can drive on meanwhile, and while you lie on the ground.

| Row | What it does |
| --- | --- |
| SPAWN | Puts any car, bike, the jet ski or the helicopter of either game beside you (the jet ski on water nearby). At most 10 spawned vehicles stay; the oldest goes first |
| SPAWN PED | Puts somebody in front of you: a townsperson, a man, a woman, a cop, an FBI agent, a soldier or one of the West Gang. Outdoors only, and at most 16 stay |
| PED IS | What they are like: COMPANION, NORMAL or NO BRAIN (see below) |
| REMOVE PEDS | Everybody you spawned goes |
| FLY | On foot: fly through anything. `Space` up, `Left Ctrl` down, `Shift` faster. Look up or down while you fly forward to climb or dive |
| TIME | An hour back or on |
| STOP THE CLOCK | The time stands still |
| MONEY | Adds $1,000 or $10,000 |
| HEALTH AND ARMOR | Both full |
| WANTED LEVEL | From no stars to six |
| ALL WEAPONS | Every weapon, with plenty of ammo |
| GOD MODE | Nothing hurts you |
| TELEPORT | Home, the hospital or the helicopter of your town; on foot and outdoors |

The people you spawn come in three kinds:

- **Companions** follow you and fight whoever is after you. When you shoot at
  people, some of your companions shoot at them, too. Cops, FBI agents,
  soldiers, gangsters and men bring their own guns; the others use their fists.
  You cannot hurt them with your fists or bullets, but your enemies can. They
  wait outside buildings and do not ride in your car, but turn up again where
  you stop. They are green on the minimap
- **Normal** people live like everybody else in town
- **No brain**: they only stand there. Do with them what you like, nobody minds:
  no wanted level, and nobody runs away or fights back

A key you give to an action under Settings > Controls no longer opens it. Fly,
god mode and the stopped clock last until the game is closed; money, weapons and
health are saved as usual.

## Mods

Mods go in the `mods` folder beside the saves; Settings > Mods lists them,
turns them on and off and opens the folder. A mod can replace the game's
files, make vehicles faster or slower, and run a script in
[Rhai](https://rhai.rs/book/) that reacts to keys, getting in and out of
vehicles and being wasted. `examples/mods/hello/` shows all of it, and
[MODDING.md](MODDING.md) explains everything a mod can do. Changes take
effect when the game is started again.

## Saves

Saves and settings are in `~/.local/share/crimelife3/`, or in
`%APPDATA%\crimelife3` on Windows. The game saves by itself
after each mission. To save into a slot, use the marker in one of your homes;
in Torina City, it is next to the bed.

## For developers

```bash
export PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig   # made by run_game.sh
export LD_LIBRARY_PATH=/tmp/cl3-alsa/lib
cargo test --offline
```

| Folder | Contents |
| --- | --- |
| `src/` | The game. Most files start with a short note on what they do |
| `assets/` | Map, models, textures and sounds |
| `tools/` | Scripts that prepared some of the assets; those in `tools/crimelife2/` read the original Crimelife 2 |
| `scripts/` | `run_game.sh`, which builds and starts the game |
| `packaging/` | Texts that go with the test builds |
| `examples/mods/` | An example mod; see [MODDING.md](MODDING.md) |

Pushing a tag such as `v1.0.0-test.2` makes GitHub build the game for both
systems, start each build once and put them on the releases page.

## Credits

- **Original game:** Sakis25 Games, with credits to Justin Jorgensen,
  programmmer5 and monkey dude
- **Menu theme:** "Livin' the Crime Life" by igogogo, made with Suno
- **Shop voices:** Aerisita, Pablo Marshal and Starchild Yeezo, made with ElevenLabs
- **Voices on the street:** Bongpal, Commander Blake, Jacob L., Joker, Quibble, Silas,
  Wilf, Blue, Lola and Seraphina, made with ElevenLabs; some of the men's screams by FilmCow
- **Built with:** Rust, Bevy, Avian (physics), and OpenGMK for reading the original game's files
- **In a headset:** bevy_oxr, and ideas from the Chasms VR Framework by chasmlol
- **Menu font:** Liberation Sans (SIL Open Font License)

## Legal

This is an unofficial fan project, not made or endorsed by Sakis25 Games.
Crimelife 3 and Crimelife 2, with their textures, models, music and sounds,
belong to Sakis25 Games, all rights reserved. They are here for preservation and study only; please do not
redistribute them.
