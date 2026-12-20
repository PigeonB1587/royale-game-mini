#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
BUILD_ROOT="$ROOT/builds/android"
ICON="$ROOT/raw-unity-project/ExportedProject/Assets/Resources/ui/mac-icon-1024.png"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
export ANDROID_HOME="$SDK"
TOOLS="$SDK/build-tools/35.0.0"

if [[ ! -f "$ICON" ]]; then
    echo "Android app icon not found: $ICON" >&2
    exit 1
fi
if ! command -v cargo-apk >/dev/null 2>&1; then
    echo "cargo-apk is required. Install it with: cargo install cargo-apk" >&2
    exit 1
fi
if [[ ! -x "$TOOLS/d8" || ! -f "$SDK/platforms/android-35/android.jar" ]]; then
    echo "Install Android SDK Build Tools 35.0.0 and platforms;android-35 under $SDK." >&2
    exit 1
fi
if [[ -z "${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}" && -d "$SDK/ndk/27.2.12479018" ]]; then
    export ANDROID_NDK_HOME="$SDK/ndk/27.2.12479018"
fi

cd "$ROOT"
mkdir -p "$BUILD_ROOT/artifacts"
# cargo-apk uses a shared intermediate APK name, regardless of architecture.
exec 9>"$BUILD_ROOT/artifacts/.build.lock"
flock 9
WORK="$(mktemp -d "$BUILD_ROOT/artifacts/.build.XXXXXX")"
trap 'rm -rf -- "$WORK"' EXIT
mkdir -p "$WORK/java" "$WORK/classes" "$WORK/dex" "$BUILD_ROOT/resources/mipmap-mdpi"

python3 - "$ICON" "$BUILD_ROOT/resources/mipmap-mdpi/ic_launcher.png" <<'PY'
from PIL import Image
import sys
Image.open(sys.argv[1]).convert("RGBA").resize((48, 48), Image.Resampling.LANCZOS).save(sys.argv[2])
PY

readarray -t CONFIG < <(python3 - <<'PY'
import tomllib
with open("Cargo.toml", "rb") as file:
    package = tomllib.load(file)["package"]
signing = package["metadata"]["android"]["signing"]["release"]
print(package["version"], signing["path"], signing["keystore_password"], sep="\n")
PY
)
VERSION="${CONFIG[0]}"
export ROYALE_KEYSTORE_PASSWORD="${CONFIG[2]}"
cargo metadata --locked --format-version 1 --filter-platform aarch64-linux-android > "$WORK/metadata.json"
readarray -t DEPS < <(python3 - "$WORK/metadata.json" <<'PY'
import json, pathlib, sys
with open(sys.argv[1]) as file:
    packages = {p["name"]: p for p in json.load(file)["packages"]}
print(pathlib.Path(packages["miniquad"]["manifest_path"]).parent)
PY
)
MQ_DIR="${DEPS[0]}"
sed -e 's/TARGET_PACKAGE_NAME/com.royalegamemini.app/g' -e 's/LIBRARY_NAME/royale_game_mini/g' \
    "$MQ_DIR/java/MainActivity.java" > "$WORK/java/MainActivity.java"
ANDROID_JAR="$SDK/platforms/android-35/android.jar"
javac --release 8 -Xlint:-options -classpath "$ANDROID_JAR" -d "$WORK/classes" \
    "$WORK/java/MainActivity.java" "$MQ_DIR/java/QuadNative.java" \
    "$BUILD_ROOT/java/moe/mivik/inputbox/InputBox.java" "$BUILD_ROOT/java/RoyaleActivity.java"
jar cf "$WORK/java-bootstrap.jar" -C "$WORK/classes" .
"$TOOLS/d8" --lib "$ANDROID_JAR" --min-api 29 --output "$WORK/dex" "$WORK/java-bootstrap.jar"

python3 "$BUILD_ROOT/tools/resources.py" stage "$BUILD_ROOT/staged-assets"
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C link-arg=-Wl,-z,max-page-size=16384"
APK_DIR="$BUILD_ROOT/cargo-target/release/apk"
for TARGET in aarch64-linux-android x86_64-linux-android; do
    case "$TARGET" in
        aarch64-linux-android) ABI=arm64-v8a ;;
        x86_64-linux-android) ABI=x86_64 ;;
    esac
    cargo apk build --release --lib --target "$TARGET" --target-dir "$BUILD_ROOT/cargo-target"

    # cargo-apk only packages native code. Add the Java bootstrap to its
    # unsigned intermediate, then align and sign the complete APK.
    cp "$APK_DIR/royale-game-mini-unaligned.apk" "$WORK/with-dex.apk"
    (cd "$WORK/dex" && "$TOOLS/aapt" add "$WORK/with-dex.apk" classes.dex)
    "$TOOLS/zipalign" -f -P 16 4 "$WORK/with-dex.apk" "$WORK/aligned.apk"
    APK="$WORK/royale-game-mini-$VERSION-$TARGET.apk"
    "$TOOLS/apksigner" sign --ks "${CONFIG[1]}" --ks-pass env:ROYALE_KEYSTORE_PASSWORD \
        --v4-signing-enabled false --out "$APK" "$WORK/aligned.apk"
    "$TOOLS/apksigner" verify "$APK"
    "$TOOLS/zipalign" -c -P 16 4 "$APK"
    python3 "$BUILD_ROOT/tools/resources.py" verify "$BUILD_ROOT/staged-assets" "$APK" "$ABI"
done

mv "$WORK/"royale-game-mini-*.apk "$BUILD_ROOT/artifacts/"
echo "Android APKs created in $BUILD_ROOT/artifacts"
