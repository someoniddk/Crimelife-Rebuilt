<div align="center">

![Crimelife III](assets/textures/s_sprite011_0.png)

**A faithful revival of a forgotten GameMaker game, rebuilt in Rust.**

</div>

Crimelife 3 is an open-world crime game by **Sakis25 Games**, made in GameMaker
between 2008 and 2013. Its engine is outdated now, and on modern Linux machines
the sound glitches badly. This project rebuilds the game with Rust and
[Bevy](https://bevyengine.org), for education and preservation.

It is a port, not a remake: the town, missions, driving and weapons follow the
original game's own code. Where the two disagree, the original wins.

> [!NOTE]
> **This project uses AI.** Much of the Rust code was written with AI tools
> (GPT and Claude), the shop voices were made with ElevenLabs, and the main menu
> theme was made with Suno. The original game, with its town, story and art, was
> made by Sakis25 Games.
> If AI-assisted projects aren't your thing, that's fine: feel free to ignore
> this one.

![The town](docs/town.png)

| Main menu | Riding the street bike |
| --- | --- |
| ![Main menu](docs/menu.png) | ![Street bike](docs/bike.png) |

## What's in the game

- **The original town**, with traffic, pedestrians and buildings you can enter:
  Burgers World, Weapon-Nation, @NLINEspot and your homes
- **Driving** with the original's car physics and body tilt, plus bikes that wheelie
- **Ten weapons**, including the grappling gun, and a **tank** with a working cannon
- **Police** with wanted levels, and a West Gang on the streets that leaves you alone until you shoot
- **Eight story missions**, all optional, plus races, taxi rides and other side jobs
- **Achievements** with the original pop-up and sound
- **Day, night and weather**, a minimap and a full town map
- **Five save slots**, plus an autosave

### New in this version

- **Two characters**: play as Eric or as Franky, who now looks like the player of
  Crimelife 2. With Franky the friends swap roles in the missions
- **Two towns**: Seaside City from Crimelife 3 and **Devit City** from
  Crimelife 2. Devit City is a sandbox without story missions. It has streets,
  traffic, police, cars and guns. You can go inside your house (save by the bed),
  your other house (the wardrobe), the art gallery and the bowling alley, where
  a game costs $50 and a strike pays $100. Its side jobs are five races, taxi
  driver, firefighter, a garage that buys stolen cars, and paramedic: take
  patients to the hospital in the ambulance before time runs out.
  Devit City is still a work in progress: it has no shops
- Ride a bike into a wall too fast and you fly over the handlebars, as in the
  original. You land on the far side of anything low, lie there for a moment and get up
- **Main menu** in the pause menu, to start over or change towns
- People are solid: you walk around them instead of through them
- A taxi cutscene at the start and a darker "wasted" scene
- Controller support: DualSense, Xbox and Joy-Con
- Settings for controls, graphics and sound
- A car radio you can tune, with your own music if you like
- Tanks crush cars, and the army's tanks shoot at you at five stars
- Light poles and phone booths that can be knocked over, as in the original
- A main menu theme, "Livin' the Crime Life"
- New ambience and shop voices, and a small park across from your house

## Running it

### Test builds

Ready-made builds for **Linux** and **Windows** (64-bit) are on the
[releases page](https://github.com/someoniddk/Crimelife3-Rust/releases).
Extract the whole folder and start `crimelife3` in it. These are early test
builds, and the game is developed on Linux, so expect more rough edges on Windows.

### From source

On **Linux** you need:

- [Rust](https://rustup.rs), version 1.95 or newer, and a C compiler such as `gcc`
- The ALSA library (`libasound.so.2`) and the udev library (`libudev.so.1`)
- A graphics card with working Vulkan drivers
- X11, or Wayland with XWayland

```bash
git clone https://github.com/someoniddk/Crimelife3-Rust.git
cd Crimelife3-Rust
cargo fetch               # only once: downloads the libraries
./scripts/run_game.sh
```

The first build takes a while. Later starts are quick.

## Controls

Every key can be changed under **Settings > Controls**.

| On foot | | In a vehicle | |
| --- | --- | --- | --- |
| Walk | `W` `A` `S` `D` | Drive and steer | `W` `A` `S` `D` or arrows |
| Run | `Shift` | Handbrake | `Space` |
| Jump | `Space` | Wheelie (bikes) | `Down` |
| Shoot / aim | Left / right mouse | Horn | `H` |
| | | Next / previous song | `R` / `T` |
| | | Radio on or off | `G` |

| Everywhere | |
| --- | --- |
| Get in or out | `E` |
| Buy or pay | `F` |
| Answer the phone | `Up` |
| Start or stop a side job | `Q` |
| Town map | `M` |
| Pause menu | `Esc` |
| Screenshot | `F12` |

Weapons: `1` pistol, `2` MK23, `3` shotgun, `4` Uzi, `5` grenade,
`6` grappling gun, `7` Molotov, `8` AK-47, `9` RPG, `-` sniper rifle,
`0` put away. In the tank, the left mouse button fires the cannon.

### Controllers

Plug one in or pair it at any time. The game shows the button names of the
controller you are using, and **Settings > Controller** lists them all.

| | Xbox | DualSense | Joy-Con |
| --- | --- | --- | --- |
| Walk, steer / look | Left / right stick | Left / right stick | Left / right stick |
| Run, handbrake | `A` | `Cross` | `B` |
| Jump | `X` | `Square` | `Y` |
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

- It plays `m4a`, `mp3`, `ogg`, `flac` and `wav`, also from folders inside the one you chose.
- The files stay where they are. Nothing is copied or changed, so if you move the
  folder, import it again.
- Opus sound in an `ogg` file and copy-protected files are not supported; the
  radio skips them.

## Saves

Saves and settings are in `~/.local/share/crimelife3/`, or in
`%APPDATA%\crimelife3` on Windows. The game saves by itself
after each mission. To save into a slot, use the marker in one of your homes;
in Devit City, it is next to the bed.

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

Pushing a tag such as `v1.0.0-test.2` makes GitHub build the game for both
systems, start each build once and put them on the releases page.

## Credits

- **Original game:** Sakis25 Games, with credits to Justin Jorgensen,
  programmmer5 and monkey dude
- **Menu theme:** "Livin' the Crime Life" by igogogo, made with Suno
- **Shop voices:** Aerisita, Pablo Marshal and Starchild Yeezo, made with ElevenLabs
- **Built with:** Rust, Bevy, and OpenGMK for reading the original game's files
- **Menu font:** Liberation Sans (SIL Open Font License)

## Legal

This is an unofficial fan project, not made or endorsed by Sakis25 Games.
Crimelife 3 and its textures, models and sounds belong to Sakis25 Games, all
rights reserved. They are here for preservation and study only; please do not
redistribute them.
