#!/usr/bin/env bash
# Convert the original GSM 6.10 radio tracks and the music of the intro to Ogg Vorbis for the Rust port.
# The original files are only read, never modified.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_dir="$root/../Crimelife-3_classic (original)/DATA/Audio"
mkdir -p "$root/assets/audio/radio"
for track in "$source_dir"/track??.wav; do
    ffmpeg -hide_banner -loglevel error -y -i "$track" -c:a libvorbis -q:a 6 \
        "$root/assets/audio/radio/$(basename "$track" .wav).ogg"
done
ffmpeg -hide_banner -loglevel error -nostdin -y -i "$source_dir/intro.wav" -c:a libvorbis -q:a 6 \
    "$root/assets/audio/intro.ogg"
# What is heard between two songs. The recording is quiet, so it is raised here.
ffmpeg -hide_banner -loglevel error -nostdin -y -i "$root/../Sounds must add/fm-radio-tuning-sweep.wav" \
    -af "volume=9dB,alimiter=limit=0.9" -map_metadata -1 -c:a libvorbis -q:a 5 \
    "$root/assets/audio/radio/tuning.ogg"
