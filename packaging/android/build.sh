#!/usr/bin/env bash
# Builds the Android app. See README.md beside this file.
#   build.sh            for phones (arm64)
#   build.sh x86_64     for the emulator on a computer
#   build.sh all        for both, in one file
set -euo pipefail
cd "$(dirname "$0")/../.."
here=packaging/android
# `packaging/quest/build.sh` has its own of these.
manifest="${CL3_MANIFEST:-$here/AndroidManifest.xml}"
API=28 TARGET_API=34

fail() { echo "build.sh: $*" >&2; exit 1; }

case "${1:-arm64}" in
    arm64) kinds=(arm64-v8a) ;;
    x86_64) kinds=(x86_64) ;;
    all) kinds=(arm64-v8a x86_64) ;;
    *) fail "arm64, x86_64 or all?" ;;
esac

sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"
[ -d "$sdk" ] || fail "no Android SDK in $sdk; set ANDROID_HOME"
newest() { find "$1" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort -V | tail -1; }
ndk="${ANDROID_NDK_HOME:-$(newest "$sdk/ndk")}"
tools="$(newest "$sdk/build-tools")"
platform="$(newest "$sdk/platforms")"
[ -n "$ndk" ] && [ -n "$tools" ] && [ -n "$platform" ] || fail "the NDK, the build tools or the platform is missing in $sdk"
clang="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
# 1.2.3 becomes 10203; a new version must have a higher number.
number="${CL3_VERSION_CODE:-$(echo "$version" | awk -F. '{print $1 * 10000 + $2 * 100 + $3}')}"

out=target/android
stage="$out/stage"
rm -rf "$stage"
mkdir -p "$stage/assets" "$stage/res/mipmap-xxhdpi" "$stage/lib"

for kind in "${kinds[@]}"; do
    case "$kind" in
        arm64-v8a) target=aarch64-linux-android ;;
        x86_64) target=x86_64-linux-android ;;
    esac
    name="${target//-/_}"
    export "CC_$name=$clang/$target$API-clang" "CXX_$name=$clang/$target$API-clang++" "AR_$name=$clang/llvm-ar"
    export "CARGO_TARGET_${name^^}_LINKER=$clang/$target$API-clang"
    # Controllers: see `src/pad/bluetooth.rs`.
    # Every phone since Android 15 may have memory pages of 16 KB.
    cargo rustc ${CL3_CARGO_FLAGS:-} --lib --release --crate-type cdylib --target "$target" -- \
        -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--wrap=AInputQueue_getEvent
    mkdir -p "$stage/lib/$kind"
    "$clang/llvm-strip" --strip-unneeded -o "$stage/lib/$kind/libcrimelife_rebuilt.so" \
        "target/$target/release/libcrimelife_rebuilt.so"
    # Libraries of others that go with it.
    if [ -n "${CL3_LIBS:-}" ]; then
        cp "$CL3_LIBS/$kind/"*.so "$stage/lib/$kind/"
    fi
done

# The game unpacks its files by this list, see `src/android.rs`.
cp -r assets/. "$stage/assets/"
(
    cd "$stage/assets"
    find . -type f ! -name files.txt | sed 's|^\./||' | LC_ALL=C sort > ../names
    { tr '\n' '\0' < ../names | xargs -0 sha256sum | sha256sum | cut -d' ' -f1; cat ../names; } > files.txt
)
cp -r "$here/res/." "$stage/res/"
cp assets/icon.png "$stage/res/mipmap-xxhdpi/icon.png"

"$tools/aapt2" compile --dir "$stage/res" -o "$stage/res.zip"
"$tools/aapt2" link -o "$stage/bare.apk" -I "$platform/android.jar" --manifest "$manifest" \
    -A "$stage/assets" --min-sdk-version "$API" --target-sdk-version "$TARGET_API" \
    --version-name "$version" --version-code "$number" "$stage/res.zip"
packed="$(unzip -Z1 "$stage/bare.apk" 'assets/*' | wc -l)"
[ "$packed" = "$(wc -l < "$stage/assets/files.txt")" ] || fail "some files did not get into the app"
# The system loads the library straight out of the app, so it stays as it is.
(cd "$stage" && zip -q -0 -r bare.apk lib)
"$tools/zipalign" -f -P 16 4 "$stage/bare.apk" "$stage/aligned.apk"

# A phone updates an app only from the same signer. Without a key of its own
# the app gets one for tests, which stays on this computer.
key="${CL3_KEYSTORE:-$HOME/.android/crimelife-test.keystore}"
pass="${CL3_KEYSTORE_PASS:-android}"
if [ ! -f "$key" ]; then
    [ -z "${CL3_KEYSTORE:-}" ] || fail "there is no $key"
    mkdir -p "$(dirname "$key")"
    keytool -genkeypair -keystore "$key" -storepass "$pass" -keypass "$pass" -alias crimelife \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Crimelife Rebuilt test" 2> /dev/null
fi
apk="$out/${CL3_APP:-crimelife-rebuilt}-$version-$(IFS=-; echo "${kinds[*]}").apk"
CL3_PASS="$pass" "$tools/apksigner" sign --ks "$key" --ks-pass env:CL3_PASS --out "$apk" "$stage/aligned.apk"
"$tools/apksigner" verify "$apk"
rm -rf "$stage" "$apk.idsig"
echo "$apk ($(du -h "$apk" | cut -f1))"
