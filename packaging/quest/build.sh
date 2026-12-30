#!/usr/bin/env bash
# Builds the app for a Quest headset. See README.md beside this file.
#   build.sh            for the headset (arm64)
#   build.sh x86_64     for the emulator, which has no headset: it plays flat
set -euo pipefail
cd "$(dirname "$0")/../.."
quest="$PWD/packaging/quest"

# The part of OpenXR that finds the headset, by Khronos (Apache 2.0). It is
# fetched once.
version=1.1.67
sum=0922d6c2ab25191437cc67658e853abae85d4e7e8987730b2f334e8053ba712e
keep="$PWD/target/openxr-loader-$version"
archive="$keep/loader.aar"
if [ ! -f "$archive" ]; then
    mkdir -p "$keep"
    curl -sSfL -o "$archive.part" \
        "https://repo1.maven.org/maven2/org/khronos/openxr/openxr_loader_for_android/$version/openxr_loader_for_android-$version.aar"
    mv "$archive.part" "$archive"
fi
echo "$sum  $archive" | sha256sum --check --quiet || {
    echo "build.sh: $archive is not what it should be; delete it and try again" >&2
    exit 1
}
unzip -qo "$archive" 'jni/*' -d "$keep"

CL3_APP=crimelife-rebuilt-quest \
    CL3_MANIFEST="$quest/AndroidManifest.xml" \
    CL3_LIBS="$keep/jni" \
    CL3_CARGO_FLAGS="${CL3_CARGO_FLAGS:-} --features vr" \
    packaging/android/build.sh "${1:-arm64}"
