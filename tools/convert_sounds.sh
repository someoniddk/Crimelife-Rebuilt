#!/usr/bin/env bash
# Convert the recordings in "must add" for the game: menu sounds, shop
# staff, the death scene and more places with a sound of their own.
# The recordings are only read, never modified.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_dir="$root/../must add"
audio="$root/assets/audio"
mkdir -p "$audio"/{ui,wasted,voices,places}
cd "$(mktemp -d)"

convert() { # source, filters, encoder, target
    ffmpeg -hide_banner -loglevel error -nostdin -y -i "$source_dir/$1" \
        -map 0:a -map_metadata -1 -af "$2" $3 "$audio/$4"
}
wav="-ar 44100 -c:a pcm_s16le"
ogg="-ar 44100 -c:a libvorbis -q:a 4"

convert "Main Menu/select.wav" anull "$wav" ui/move.wav
convert "Main Menu/SELECTED PICKED out.wav" anull "$wav" ui/pick.wav
# Two seconds of silence follow the sound itself.
convert "Main Menu/select 2.wav" "atrim=end=0.5" "$wav" ui/leave.wav
convert "Main Menu/blipSelect.wav" anull "$wav" ui/blip.wav
# The theme of the main menu. It ends and begins quietly, so it repeats well.
convert "Main Menu/LIVIN' THE CRIME LIFE.mp3" anull "-c:a libvorbis -q:a 6" theme.ogg

convert "Wasted/heartbeat.wav" anull "$wav" wasted/heartbeat.wav
convert "Wasted/random.wav" anull "$wav" wasted/rumble.wav
convert "Wasted/random(1).wav" anull "$wav" wasted/ringing.wav
convert "Wasted/random(2).wav" anull "$wav" wasted/drop.wav

# The gain brings these to a mean level of about -25 dB.
place() {
    convert "New Ambient/$1" "volume=$2dB,alimiter=limit=0.8:level=false" "$ogg" "places/$3.ogg"
}
place "industrial-atmosphere.mp3" 10 industry
place "mc-donalds-quiet-restaurant.mp3" -1 restaurant

# A loop without a gap: what follows `end` fades into what comes before
# `start` + `fade`. The mixer blends the last 0.02 seconds into the first ones,
# so these are the same.
seamless() { # source, start, end, fade, curve, gain in dB, target
    local from to
    from="$(awk "BEGIN { print $2 + $4 }")"
    to="$(awk "BEGIN { print $3 + $4 }")"
    ffmpeg -hide_banner -loglevel error -nostdin -y -i "$source_dir/New Ambient/$1" \
        -map_metadata -1 -filter_complex "
            [0:a]aresample=44100,asplit=4[a][b][c][d];
            [a]atrim=$from:$3,asetpts=PTS-STARTPTS[body];
            [b]atrim=$3:$to,asetpts=PTS-STARTPTS,afade=t=out:d=$4:curve=$5[tail];
            [c]atrim=$2:$from,asetpts=PTS-STARTPTS,afade=t=in:d=$4:curve=$5[head];
            [tail][head]amix=inputs=2:normalize=0[seam];
            [d]atrim=start=$from:duration=0.02,asetpts=PTS-STARTPTS[again];
            [body][seam][again]concat=n=3:v=0:a=1,
            volume=$6dB,alimiter=limit=0.8:level=false[out]" \
        -map "[out]" $ogg "$audio/places/$7.ogg"
}
# The last second of this one is silent.
seamless "backyard-ambience-day.wav" 0 124.5 2 qsin 26 day
seamless "night-time-amb.wav" 0 25.5 1 qsin 27 night
# Two waves roll in; the rest of the recording is silent.
seamless "ambience beach.mp3" 1 23.5 2.5 qsin 5 beach
seamless "room-tone-small-apartment.wav" 0 109 1 qsin 29 room
# The track fades out, but it repeats itself every twelve bars at 110 beats a
# minute. These are twenty-four of them.
seamless "rock-music-loop.mp3" 2 54.3636 0.3 tri -9 rock

# All lines equally loud. A welcome waits for the door to close.
voice() { # folder, file, target, pause in milliseconds, subfolder
    convert "Voices/$1 (Employee)/${5:-}voice_preview_$2.mp3" \
        "loudnorm=I=-16:TP=-1.5:LRA=7,adelay=${4:-0}:all=1" "$ogg" "voices/$3.ogg"
}
burgers="aerisita - sassy and comedic"
voice "Burgers World" "$burgers(9)" burgers_welcome 600
voice "Burgers World" "$burgers(1)" burgers_order_1
voice "Burgers World" "$burgers(8)" burgers_order_2
voice "Burgers World" "$burgers(3)" burgers_sold_1 400
voice "Burgers World" "$burgers(5)" burgers_sold_2 400
voice "Burgers World" "$burgers(6)" burgers_sold_3 400
voice "Burgers World" "$burgers(7)" burgers_sold_4 400
voice "Burgers World" "$burgers(2)" burgers_broke_1
voice "Burgers World" "$burgers(4)" burgers_broke_2
voice "Burgers World" "$burgers" burgers_goodbye
online="starchild yeezo - confident, laid-back"
voice "OnlineSpot" "$online" online_welcome 600
voice "OnlineSpot" "$online(1)" online_goodbye
weapons="pablo marshal - easygoing and lispy"
voice "Weapon-Nation" "$weapons" weapons_welcome 600
voice "Weapon-Nation" "$weapons(2)" weapons_sold_pistol 400
voice "Weapon-Nation" "$weapons(1)" weapons_sold_big 400
voice "Weapon-Nation" "$weapons(3)" weapons_goodbye
# The lines added later: talking to the dealer, the dearer wares, no money.
added() { # number of the recording, target, pause in milliseconds
    voice "Weapon-Nation" "$weapons$1" "$2" "${3:-0}" "NEW LINES/"
}
added "" weapons_talk 200
added "(1)" weapons_sold_flamethrower 400
added "(2)" weapons_sold_armor 400
added "(5)" weapons_sold_shotgun 400
added "(6)" weapons_sold_rocket 400
added "(3)" weapons_broke_1
added "(4)" weapons_broke_2

# The flamethrower and people on fire. The loop and the bursts keep the
# loudness they were recorded with; the quiet crackle is brought up to it.
mkdir -p "$audio/fire"
fire="Flamethrower and Fire sounds"
mono="-ac 1 $wav"
convert "$fire/flamethrower-loop.wav" anull "$mono" fire/flamethrower.wav
# The second burst of the recording: how it catches, and how it dies away.
convert "$fire/flamethrower_weapon_long_bursts.wav" \
    "atrim=14.45:14.95,asetpts=PTS-STARTPTS,afade=t=out:st=0.35:d=0.15" "$mono" fire/ignite.wav
convert "$fire/flamethrower_weapon_long_bursts.wav" \
    "atrim=26.1:27.45,asetpts=PTS-STARTPTS,afade=t=in:d=0.03" "$mono" fire/release.wav
convert "$fire/burning_wood_2.flac" \
    "atrim=0:24,asetpts=PTS-STARTPTS,loudnorm=I=-24:TP=-3:LRA=7" "$mono" fire/burning.wav
