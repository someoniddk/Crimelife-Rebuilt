# Cinema video player (Torina City)

## Intent
The cinema of Torina City has a bare white screen. The player can watch their
own videos or a pasted link (YouTube or any other) on it: the hall goes dark
and the video plays, with sound.

## Goals
- A floor marker in front of the screen opens a menu: MY VIDEOS (video files
  in `~/Videos` and in `videos/` next to the game), PASTE A LINK, CANCEL.
- PASTE A LINK is a text box: typing, Backspace, Ctrl+V (`wl-paste`, `xclip`
  or `xsel`), Enter to play, Escape or F to go back.
- While it plays the hall dims, the video fills the screen (black bars keep its
  shape), the sound goes through the game's own mixer in step with the
  picture, and the hall's ambience is silent.
- ENTER pauses and resumes, F stops; leaving the hall, dying or the pause
  menu stop or pause it. The lights come back when it stops.
- Links are downloaded with `yt-dlp` (up to 480p) into
  `~/.local/share/crimelife3/videos`, with the percentage on screen. The file
  is deleted when the video ends, is stopped, or fails, and when the game
  quits. That folder never holds more than 10 files: before a download the
  oldest are deleted until there is room.
- A failed download or unreadable file says why on screen; the game never
  crashes for it.

## Non-goals
Seeking, subtitles, playlists, gamepad text entry, higher than 480p.

## Approaches
1. **The VideoPlay crates** (`bevy-ffmpeg`, `bevy_gst_video`): need the
   FFmpeg development libraries (not installed), target Bevy 0.18, one has no
   sound and the other plays sound past the game. Rejected.
2. **`ffmpeg` and `yt-dlp` as programs** (chosen): one `ffmpeg` writes RGBA
   frames of a fixed size, another 48 kHz stereo samples, each read on a
   thread. No new libraries. Picture follows the count of samples the mixer
   has played; without sound it follows the wall clock.
3. Streaming YouTube without a download: rejected; the user asked for
   downloaded files that are cleaned up.

## Calls made
- Dimming is black distance fog on the camera; the screen's material has fog
  off. Everything in the game is unlit, so there are no lights to turn down.
- Film sound uses the Music volume.
- Watching is free.
