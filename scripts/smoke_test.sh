#!/usr/bin/env bash
# smoke_test.sh <folder> <linux|windows>: starts a packed game once on a machine
# without a graphics card, and succeeds if it draws a picture of the town.
set -uo pipefail

mkdir -p smoke
smoke="$(cd smoke && pwd)"
cd "$1" || exit 1
picture="$smoke/town.png"
log="$smoke/log.txt"
start=(./crimelife3)
if [[ "$2" == windows ]]; then
    picture="$(cygpath -w "$picture")"
    start=(./crimelife3.exe)
else
    start=(xvfb-run -a -s "-screen 0 1280x720x24" ./crimelife3)
fi

CL3_SHOT="$picture" CL3_SAVE="$smoke/save.txt" "${start[@]}" > "$log" 2>&1 &
game=$!
for _ in $(seq 150); do
    sleep 2
    [[ -s "$smoke/town.png" ]] && break
    kill -0 "$game" 2>/dev/null || break
done
# It has to keep running after the picture, too.
sleep 5
alive=no
kill -0 "$game" 2>/dev/null && alive=yes
if [[ "$2" == windows ]]; then
    taskkill //F //IM crimelife3.exe > /dev/null 2>&1
else
    pkill -x crimelife3
fi

tail -n 40 "$log"
if [[ ! -s "$smoke/town.png" || "$alive" == no ]] || grep -q "panicked at" "$log"; then
    echo "The game did not start properly (still running: $alive)." >&2
    exit 1
fi
echo "The game started and drew the town."
