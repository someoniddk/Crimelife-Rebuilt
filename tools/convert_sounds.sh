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

# Passers-by. Each recording is brought to the same loudness as a whole, as
# most are too short for `loudnorm` to do so evenly; the limiter takes the
# peaks. Silence before and after is cut off.
mkdir -p "$audio/voices/peds"
level() { # recording, target, loudness in LUFS, part to use (from:to)
    local trim="silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.02"
    local cut="aresample=44100,aformat=sample_fmts=flt:channel_layouts=mono"
    [ -z "${4:-}" ] || cut="$cut,atrim=$4,asetpts=PTS-STARTPTS,afade=t=in:d=0.01"
    cut="$cut,$trim,areverse,$trim,afade=t=in:d=0.03,areverse"
    local loud
    loud="$(ffmpeg -hide_banner -nostdin -i "$source_dir/$1" \
        -af "$cut,apad=pad_dur=0.5,ebur128" -f null - 2>&1 | awk '$1 == "I:" { last = $2 } END { print last }')"
    convert "$1" \
        "$cut,volume=$(awk "BEGIN { print $3 - ($loud) }")dB,alimiter=limit=0.8:level=false:attack=1:release=30" \
        "$ogg" "$2.ogg"
}
# What the shopkeepers say to somebody with six stars.
crazy() { # folder, recording, target
    level "Voices/6 stars crazy employee/$1/voice_preview_$2.mp3" "voices/$3" -16
}
crazy "Weapon Nation" "$weapons" weapons_betrayal
for number in 1 2 3 4; do
    crazy "Weapon Nation" "$weapons($number)" "weapons_fight_$number"
done
crazy "Burgers World" "$burgers" burgers_robbed
crazy "Burgers World" "$burgers(1)" burgers_mercy
crazy "Onlinespot" "$online" online_robbed
crazy "Onlinespot" "$online(2)" online_gives_in
crazy "Onlinespot" "$online(3)" online_mercy
crazy "Onlinespot" "$online(1)" online_broke
street() {
    level "Voices/Peds/$1" "voices/peds/$2" "${@:3}"
}
men="Male/Elevenlabs voices/voice_preview_"
women="Female/ElevenLabs/voice_preview_"
street "${men}bongpal - cheerful, clear and measured.mp3" boogers -16
street "${men}joker - sarcastic & insidious.mp3" spying -16
street "${men}quibble - silly & wacky(1).mp3" burgers_world -16
street "${men}quibble - silly & wacky.mp3" new_card -16
street "${men}wilf - cheerful, quirky & northern.mp3" great_time -16
street "${men}quibble - silly & wacky(2).mp3" watch_it -16
street "${men}silas - weathered villain.mp3" watch_it_gruff -16
street "${men}jacob l. - military & tactical commander.mp3" move_away -16
street "${men}commander blake (2).mp3" stop -14
street "${men}commander blake (3).mp3" killing_me -14
street "${men}commander blake (4).mp3" crazy_shooter -14
street "${men}commander blake (5).mp3" shooting_everyone -14
street "${men}commander blake .mp3" holy_move -14
street "Male/Runaway.wav" run_away -14
street "${women}seraphina - regal villainess.mp3" no_time -16
street "${women}blue - melancholic & reflective.mp3" dont_hurt_me -15
street "${women}lola - female action character.mp3" you_have_a_gun -14
# The lines added later.
men="NEW LINES/Male/voice_preview_"
women="NEW LINES/Female/voice_preview_"
street "${men}bongpal - cheerful, clear and measured(1).mp3" boogers_yummy -16
street "${men}bongpal - cheerful, clear and measured.mp3" boogers_speak -16
street "${men}joker - sarcastic & insidious.mp3" hot_dogs -16
street "${men}joker - sarcastic & insidious(1).mp3" out_of_my_face -16
street "${men}joker - sarcastic & insidious(2).mp3" robbed_a_store -16
street "${men}joker - sarcastic & insidioussss.mp3" move_it -14
street "${women}blue - melancholic & reflective.mp3" car_shop -16
street "${women}blue - melancholic & reflective(1).mp3" new_wig -16
street "${women}blue - melancholic & reflective(2).mp3" drug_money -16
street "${women}lola - female action character.mp3" weapon_nation -16
street "${women}lola - female action character(5).mp3" burgers_employee -16
street "${women}lola - female action character(6).mp3" standing_around -16
street "${women}lola - female action character(1).mp3" my_car -14
street "${women}lola - female action character(2).mp3" woman_stop -14
street "${women}lola - female action character(3).mp3" woman_shit -14
street "${women}lola - female action character(4).mp3" dont_kill_me -14
street "${women}seraphina - regal villainess.mp3" hit_and_run -16
street "${women}seraphina - regal villainess(1).mp3" watch_your_step -16
street "${women}seraphina - regal villainess(2).mp3" the_lights -16
street "${women}seraphina - regal villainess(3).mp3" card_game -16
street "${women}seraphina - regal villainess(4).mp3" what_the_hell -15
street "${women}seraphina - regal villainess(5).mp3" woman_run -14
men="Male/Elevenlabs voices/voice_preview_"
# Cries. The first recording of a woman has three in a row.
street "Female/female-scream-01.wav" woman_cry_1 -13 0.3:2.0
street "Female/female-scream-01.wav" woman_cry_2 -13 2.3:4.0
street "Female/female-scream-01.wav" woman_cry_3 -13 5.6:6.9
street "Female/female-scream-02.wav" woman_cry_4 -13
street "Female/girl-screaming_01.wav" woman_cry_5 -13
street "Female/womanscream.wav" woman_cry_6 -13
for number in {1..22}; do
    street "Male/Filmcow SFX/scream $number.wav" "man_cry_$number" -13
done
street "${men}commander blake (1).mp3" man_cry_23 -13

# The police and the West Gang.
cop() { # number of the recording, target
    level "Voices/Cops/voice_preview_ronny ratze - saxonian soldier$1.mp3" "voices/peds/cop_$2" -14
}
cop "" freeze
cop "(1)" open_fire
cop "(2)" the_law
cop "(3)" dead
cop "(4)" arrest
cop "(5)" running
cop "(6)" resisting_arrest
cop "(7)" resisting
gang() { # number of the recording, target, loudness in LUFS
    level "Voices/West Gang/voice_preview_deion - deep, rhythmic, and smooth$1.mp3" "voices/peds/gang_$2" "$3"
}
gang "" whats_up_homie -16
gang "(12)" whats_up_bro -16
gang "(11)" sup -16
gang "(10)" dont_mess -15
gang "(1)" die -14
gang "(2)" die_too -14
gang "(3)" west_gang_now -14
gang "(4)" break_bones -15
gang "(5)" insult -14
gang "(6)" shoot_him -14
gang "(7)" for_money -15
gang "(8)" curse -14
gang "(9)" crime_life -15

# Blood and death: torn off limbs, breaking bones, what a bullet does, and the
# last breaths of a man. The long recordings hold several in a row.
mkdir -p "$audio/gore"
gore="Blood & death sound effect"
level "$gore/blood-splatter-explode.mp3" gore/burst -14 0.05:1.45
level "$gore/community-hugecrack.mp3" gore/crack_1 -16
level "$gore/bones_crunch_human_bone.mp3" gore/crack_2 -16 5.0:6.2
level "$gore/bones_crunch_human_bone.mp3" gore/crack_3 -16 18.4:19.3
level "$gore/squishes.mp3" gore/squish_1 -17 0.36:0.9
level "$gore/squishes.mp3" gore/squish_2 -17 1.84:2.7
level "$gore/squishes.mp3" gore/squish_3 -17 3.7:4.5
level "$gore/squishes.mp3" gore/squish_4 -17 5.96:6.9
level "$gore/squishes.mp3" gore/squish_5 -17 8.0:8.7
level "$gore/squelches.mp3" gore/squish_6 -19 2.98:3.95
level "$gore/pfranzen__guy-choking.mp3" gore/choke_1 -17 1.37:3.7
level "$gore/man-choking-on-blood.wav" gore/choke_2 -18 2.7:6.75
level "$gore/man-choking-on-blood.wav" gore/choke_3 -18 9.9:14.4

# The friends from Miami Traffic 3, whose recordings lie in a folder of their own.
mkdir -p "$audio/voices/friends"
friend() { # folder, recording, target
    level "../Miami Traffic 3/Voices/$1.mp3" "voices/friends/$2" -16
}
binnibon="Binnibon/voice_preview_sheldon - quirky, clever, enthusiastic"
friend "$binnibon" binnibon_answers
friend "$binnibon(6)" binnibon_comes
friend "$binnibon(1)" binnibon_for_eric
friend "$binnibon(2)" binnibon_for_franky
friend "$binnibon(3)" binnibon_eric
friend "$binnibon(4)" binnibon_franky
friend "$binnibon(5)" binnibon_west_gang
friend "$binnibon(7)" binnibon_help
friend "$binnibon(8)" binnibon_revive
friend "Binnibon/sssss" binnibon_great
gomez="Gomez/voice_preview_samar - deep & romantic lover boy"
friend "$gomez" gomez_answers
friend "$gomez(1)" gomez_comes
friend "$gomez(2)" gomez_help
friend "$gomez(3)" gomez_revive
friend "$gomez(4)" gomez_binnibon
friend "$gomez(5)" gomez_franky
friend "$gomez(6)" gomez_eric
friend "$gomez(7)" gomez_fight

# Recorded later: about guns, about being helped, and small talk.
friend "Binnibon/NEW/voice_preview_sheldon - quirky, clever, enthusiastic" binnibon_lost_gun
friend "Binnibon/NEW/voice_preview_sheldon - quirky, clever, enthusiastic(1)" binnibon_no_ammo
friend "Binnibon/NEW/voice_preview_sheldon - quirky, clever, enthusiastic(2)" binnibon_thanks
friend "Binnibon/NEW/voice_preview_sheldon - quirky, clever, enthusiastic(3)" binnibon_gun_place
friend "Binnibon/NEW/voice_preview_sheldon - quirky, clever, enthusiastic(4)" binnibon_dont_hurt_him
friend "Binnibon/NEW/fefsf" binnibon_asks_gomez
friend "Binnibon/NEW/hytjgvvcbc" binnibon_sheepway
friend "Gomez/NEW/voice_preview_samar - deep & romantic lover boy" gomez_burgers
friend "Gomez/NEW/voice_preview_samar - deep & romantic lover boy(1)" gomez_boogers
friend "Gomez/NEW/voice_preview_samar - deep & romantic lover boy(2)" gomez_laughs
friend "Gomez/NEW/voice_preview_samar - deep & romantic lover boy(3)" gomez_laughs_long
friend "Gomez/NEW/hthtrhr" gomez_got_you

# Eric and Franky, each of them a friend of the other.
hero() { # folder and recording, target
    level "Phone vocals/$1.mp3" "voices/friends/$2" -16
}
eric="Eric/voice_preview_vic - casual, young and natural"
hero "$eric" eric_franky
hero "$eric(1)" eric_great_to_see_you
hero "$eric(2)" eric_been_a_while
hero "$eric(3)" eric_no_ammo
hero "$eric(4)" eric_lost_gun
hero "$eric(5)" eric_blow_them_up
hero "$eric(6)" eric_no_fear
hero "$eric(7)" eric_gomez
hero "$eric(8)" eric_binnibon
hero "Eric/er" eric_oof
hero "Eric/errrr" eric_ooh
hero "Eric/grdgedww" eric_to_the_dealer
franky="Franky/voice_preview_kel - calm, authentic & deep"
hero "$franky" franky_eric
hero "$franky(1)" franky_binnibon
hero "$franky(2)" franky_gomez
hero "$franky(3)" franky_no_ammo
hero "$franky(4)" franky_curses
hero "$franky(5)" franky_move_it
hero "$franky(6)" franky_old_friend
hero "$franky(7)" franky_is_franky
hero "$franky(8)" franky_rule_this_city
hero "$franky(9)" franky_what_games
hero "$franky(1)frrrrr" franky_no_gamer
hero "$franky(2) frr" franky_last_time
hero "Franky/grdg" franky_to_the_dealer
hero "Franky/ElevenLabs_2026-12-27T09_49_35_Kel - Calm, Authentic & Deep_pvc_s50_sim75_v4" franky_got_you

# The dealer of Weapon-Nation about whom the player brings along.
owner() { # number of the recording, target
    level "Phone vocals/Weapon nation guy reaction to people entering/voice_preview_pablo marshal - easygoing and lispy$1.mp3" \
        "voices/$2" -15
}
owner "" weapons_catboy
owner "(1)" weapons_three
owner "(2)" weapons_four
owner "(3)" weapons_eric
owner "(4)" weapons_franky

# The phone: what one hears until the other side answers, two seconds of
# 440 and 480 Hz, and its end.
mkdir -p "$audio/phone"
ffmpeg -hide_banner -loglevel error -nostdin -y -f lavfi \
    -i "aevalsrc=0.16*(sin(2*PI*440*t)+sin(2*PI*480*t)):s=44100:d=1.6" \
    -af "highpass=f=300,lowpass=f=3400,afade=t=in:d=0.02,afade=t=out:st=1.57:d=0.03" $mono "$audio/phone/calling.wav"
ffmpeg -hide_banner -loglevel error -nostdin -y -f lavfi \
    -i "aevalsrc=0.2*sin(2*PI*425*t)*lt(mod(t\,0.24)\,0.13):s=44100:d=0.6" \
    -af "afade=t=out:st=0.55:d=0.05" $mono "$audio/phone/ended.wav"
