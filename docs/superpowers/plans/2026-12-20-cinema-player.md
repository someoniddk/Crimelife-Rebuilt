# Cinema Video Player Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Play the player's videos or a downloaded link on the screen of Torina City's cinema, with sound, while the hall dims.

**Architecture:** `src/film.rs` knows nothing of the game: it lists videos, keeps the download folder small, runs `yt-dlp` and two `ffmpeg` processes, and hands out frames and a `mixer::Song`. `src/cinema.rs` is the game side: marker, menus, screen, camera, fog, hints. The mixer gains a film channel that counts played frames.

**Tech Stack:** Rust 2021, Bevy 0.19, the `ffmpeg` and `yt-dlp` programs; no new crates.

**Spec:** `docs/superpowers/specs/2026-12-20-cinema-player-design.md`

## Global Constraints
- Build and test offline: `PKG_CONFIG_PATH=/tmp/cl3-alsa/pkgconfig LD_LIBRARY_PATH=/tmp/cl3-alsa/lib cargo test --offline`; 0 warnings.
- Download folder `progress::data_file("videos")`; at most 10 files (`CACHE_LIMIT = 10`).
- yt-dlp format `b[height<=480][ext=mp4]/b[height<=480]/bv*[height<=480]+ba/b`.
- Frames 1520×440 RGBA at 30 fps (the screen is 380×110 room pixels, drawn from x 258–638 at y 102, z 10–120 of `object2394`).
- Sound s16le, 2 channels, 48000 Hz (`mixer::RATE`).
- No temporary `T_*` hooks are left behind.

## Review Focus
- A link that is not a video, or yt-dlp failing: message on screen, the half-downloaded file removed (test: `cancel_removes_partial_files`).
- A video without a sound track: the picture still plays on the wall clock (test: `clock_runs_on_without_sound`).
- Leaving the hall, dying or quitting mid-film: processes killed, download deleted (test: `dropping_a_download_deletes_it`).
- The pause menu while a film plays: sound and picture stop together (`Film::set_paused`, checked in the game).
- 10 old files left by a crash: the oldest go first (test: `cache_keeps_room_for_one_more`).

---

### Task 1: Mixer film channel
**Files:** Modify `src/mixer.rs`, `src/audio.rs`
**Produces:** `Song::played_frames() -> u64`; `MixerHandle::film(Option<&Arc<Song>>, gain: f32)`; `GameAudio::film(...)` (call every frame).
- [ ] Test `film_frames_are_counted_and_heard`: a Song of 4800 frames fed through `handle.film`, render 0.2 s, `played_frames()` == 4800 and output non-silent.
- [ ] Implement: `played: AtomicU64` counted in `Broadcast::frame`; `Command::Film`, `film: Vec<Broadcast>` mixed on the Music volume, not muffled.

### Task 2: film.rs (videos, cache, link, clock, processes)
**Files:** Create `src/film.rs`
**Produces:** `videos(folders: &[PathBuf]) -> Vec<PathBuf>`; `cache_room(dir, limit)`; `Source::from_text(&str) -> Result<Source, String>` (`File(PathBuf)`, `Stream(String)`, `Download(String)`); `Download::start(url, dir) / progress() / poll() -> Option<Result<PathBuf,String>>`, deleting its files on drop unless kept; `Film::open(path_or_url) / next_frame(dt) -> Option<Vec<u8>> / song() / set_paused / finished() / error()`; `FilmClock`.
- [ ] Tests: `videos_are_listed_by_name_and_only_videos`, `cache_keeps_room_for_one_more`, `links_are_told_apart`, `clock_follows_the_sound`, `clock_runs_on_without_sound`, `cancel_removes_partial_files`, `dropping_a_download_deletes_it`.

### Task 3: Text entry in dialogs
**Files:** Modify `src/dialog.rs`, `src/menu.rs`
**Produces:** `MenuKind::{Cinema, Videos, Link}`; `Dialogs::entry: String`; in a `Link` menu: typed text, Backspace, Ctrl+V, Enter → `Choice::Picked(0)`, Escape/F → `Closed`; Escape there does not open the pause menu.
- [ ] Test `typing_fills_the_link_box` on a pure `edit_entry(&mut String, key events)` helper.

### Task 4: cinema.rs and wiring
**Files:** Create `src/cinema.rs`; modify `src/main.rs`, `src/ambience.rs`, `README.md`, `AGENTS.md`
- [ ] Marker at hall corner + (448, 200); menus; download notice `DOWNLOADING 45%`; screen quad with unlit, fog-free material; held player and fixed camera; fog dim 0→0.9 and back with the saved falloff restored; hint `ENTER Pause   F Stop`; stops on leaving or death, pauses while dialogs or the pause menu are up; ambience silent.
- [ ] Test `the_screen_lies_on_the_wall_of_the_hall`.
- [ ] In the game: screenshots of the menu, a local video, a YouTube link; cache folder empty afterwards.
