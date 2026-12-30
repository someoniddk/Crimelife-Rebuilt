# The Android app

The same game as on a computer, with controls on the screen. No Java: the
system's `NativeActivity` loads the game as a library (`src/lib.rs`), and
`src/android.rs` does what only a phone needs.

![The game in the emulator, with its controls on the screen](../../docs/new_android.jpg)

It is **not finished**; see [What is missing](#what-is-missing).

## Building it

On Linux, with the Android SDK in `~/Android/Sdk` or in `ANDROID_HOME`:

- the NDK, the build tools and a platform (tested: `ndk;28.2.13676358`,
  `build-tools;35.0.0`, `platforms;android-35`)
- `java`, `keytool`, `zip` and `unzip`
- `rustup target add aarch64-linux-android x86_64-linux-android`

```bash
packaging/android/build.sh            # for phones (arm64)
packaging/android/build.sh x86_64     # for the emulator
packaging/android/build.sh all        # both in one file
```

The app is put into `target/android/`. To install it on a phone with USB
debugging turned on:

```bash
~/Android/Sdk/platform-tools/adb install -r target/android/crimelife-rebuilt-*-arm64-v8a.apk
```

It needs Android 9 or newer and Vulkan.

| Variable | What for |
| --- | --- |
| `CL3_KEYSTORE`, `CL3_KEYSTORE_PASS` | The key that signs the app. Without them it is a test key in `~/.android/crimelife-test.keystore`. A phone updates an app only if the key stays the same, so keep the real one safe and out of the repository |
| `CL3_VERSION_CODE` | A higher number for every version given to players; made from the version in `Cargo.toml` otherwise |
| `CL3_CARGO_FLAGS` | For example `--offline -j4` |

## How it works

- **Files:** the app carries `assets/`. At the first start, and after an update,
  they are unpacked into the app's own folder, because the game reads them as
  ordinary files. So the game takes its space twice. That start takes longer, and shows
  only the icon.
- **Saves and mods** are in `Android/data/io.github.someoniddk.crimeliferebuilt/files/crimelife3/`,
  which a computer sees over USB. Removing the app removes them.
- **Controls:** `src/pad/touch.rs`. `CL3_TOUCH=1 ./scripts/run_game.sh` shows
  them on a computer. The left thumb walks (pushed further: runs), the rest of the
  screen looks around. AIM stays on until it is tapped again. The phone's own
  Back button opens the pause menu, or leaves what is open.
- **Controllers**, by Bluetooth or USB: `src/pad/bluetooth.rs`. Pair them in the
  phone's settings. The buttons on the screen go away while a controller is used,
  and come back at a touch or when it is switched off. The window library does not
  pass on sticks, so the linker puts a function of ours in front of the system's
  `AInputQueue_getEvent` (`--wrap` in `build.sh`; without it the app does not start).
- **Music for the car radio:** Settings > Audio > FIND MUSIC. The phone asks once
  whether the game may read music. Then it plays what is in `Music` and `Download`,
  also on a memory card; each further press picks one single folder.
- When the game comes back from behind another app, it is paused.
- Some changes of the system, such as the colours of a new wallpaper, make it close
  and open the window of every app. Then the game starts anew.

## The emulator

On a computer with NVIDIA's driver, version 37 of the emulator crashes at the start in
`cuDeviceGetCount`. A stand-in for `libcuda.so.1` that knows no graphics card,
loaded with `LD_PRELOAD`, helps. The emulator and a build at the same time need
more than 16 GB of memory.

## What is missing

- **Speed.** It is playable on a real phone: a Google Pixel 10 showed 30 to 40 frames a
  second in Seaside City and 28 to 30 in Torina City. Since then drawing has been made
  about twice as fast in a test on a computer; that has not been measured on a phone yet.
  Older phones will be slower
- The cinema's own videos and links, which need `ffmpeg` and `yt-dlp`
- Opening the mods folder from the settings
- Trying real controllers: so far only pretend ones (`adb shell uinput`) have been used
- Rumble, and moving the buttons about
- A build by GitHub, and a key for real releases
