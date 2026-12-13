#!/usr/bin/env bash
# Convert the ambience recordings to Ogg Vorbis, all equally loud.
# The recordings are only read, never modified; see assets/audio/ambience/LICENSE.txt.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_dir="$root/../cmrn-bg_ambience"
target="$root/assets/audio/ambience"
mkdir -p "$target"
cp "$source_dir/terms of use.txt" "$target/LICENSE.txt"
cd "$(mktemp -d)"
# name and the gain in dB that brings it to a mean level of about -25 dB
while read -r name gain; do
    ffmpeg -hide_banner -loglevel error -nostdin -y -i "$source_dir/$name-amb.wav" \
        -af "volume=${gain}dB,alimiter=limit=0.8:level=false" -ar 44100 \
        -c:a libvorbis -q:a 4 "$target/$name.ogg"
done <<'TRACKS'
campfire -6
creepy -2
hospital 0
winter-night 1.5
TRACKS
