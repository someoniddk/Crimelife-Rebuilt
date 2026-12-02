#!/usr/bin/env bash
set -euo pipefail

project_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
audio_support="/tmp/cl3-alsa"
alsa_library="$(ldconfig -p | awk '$1 == "libasound.so.2" && !found { path = $NF; found = 1 } END { if (found) print path }')"

if [[ -z "$alsa_library" || ! -f "$alsa_library" ]]; then
    echo "ALSA runtime library (libasound.so.2) was not found." >&2
    exit 1
fi

mkdir -p "$audio_support/lib" "$audio_support/pkgconfig"
ln -sfn "$alsa_library" "$audio_support/lib/libasound.so"
cat > "$audio_support/pkgconfig/alsa.pc" <<'EOF'
prefix=/tmp/cl3-alsa
libdir=${prefix}/lib
Name: alsa
Description: ALSA runtime library compatibility shim for generated Rust bindings
Version: 1.2.0
Libs: -L${libdir} -lasound
Cflags:
EOF

export PKG_CONFIG_PATH="$audio_support/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cd "$project_root"
exec cargo run --offline "$@"
