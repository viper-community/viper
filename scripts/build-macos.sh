#!/bin/sh
# Build only the three embedded DLLs, the native CLI and the Finder app.
set -eu
cd "$(dirname "$0")/.."
root=$(pwd -P)
# Keep host proc-macro dylibs intact for the macOS 27 dynamic loader.
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP=none
export MACOSX_DEPLOYMENT_TARGET=15.0
export CARGO_TARGET_DIR="$root/target/macos"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist
stage=$(mktemp -d "$root/dist/.macos.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/VIper.app"
bin="$app/Contents/MacOS"
res="$app/Contents/Resources"
mkdir -p "$bin" "$res"

rustup target add x86_64-pc-windows-msvc aarch64-apple-darwin
remap=$(printf '"--remap-path-prefix=%s=%s", ' "$HOME" '~' "${CARGO_HOME:-$HOME/.cargo}" cargo "$(rustc --print sysroot)" rust "$root" viper)
for dir in mods/examples/trainer mods/examples/kbm mods/hotload; do
    (cd "$dir" && cargo build --release --config "target.x86_64-pc-windows-msvc.rustflags=[$remap]")
done
dlls="$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release"
export VIPER_DEFAULT_MOD="$dlls/viper_trainer.dll"
export VIPER_KBM_MOD="$dlls/viper_kbm.dll"
export VIPER_HOT_LOADER="$dlls/viper_hotload.dll"
for file in "$VIPER_DEFAULT_MOD" "$VIPER_KBM_MOD" "$VIPER_HOT_LOADER"; do
    [ -s "$file" ] || { echo "Missing $file" >&2; exit 1; }
done
cargo build --release --locked --target aarch64-apple-darwin -p viper-play \
    --config "target.aarch64-apple-darwin.rustflags=[$remap]"
cp "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/viper" "$bin/viper"
(cd crates/viper-play/ui && bun install --frozen-lockfile && bun run build --outDir "$stage/ui")
cp "$stage/ui/index.html" "$res/"
cp LICENSE "$res/LICENSE.txt"
cp crates/viper/menu/DejaVu-LICENSE "$res/DejaVu-LICENSE.txt"
cp docs/macos.md "$res/"
sed -e "s/VERSION/${version%%-*}/g" -e "s/FULL_RELEASE/$version/" packaging/macos/Info.plist > "$app/Contents/Info.plist"
icons="$stage/VIper.iconset"
mkdir "$icons"
for n in 16 32 128 256 512; do
    sips -z "$n" "$n" media/portwatch/icon.png --out "$icons/icon_${n}x$n.png" >/dev/null
    size=$((n * 2))
    sips -z "$size" "$size" media/portwatch/icon.png --out "$icons/icon_${n}x$n@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$res/VIper.icns"
xcrun swiftc -O -target arm64-apple-macosx15.0 packaging/macos/main.swift -o "$bin/VIperLauncher"
codesign --force --sign - "$bin/viper"
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "$stage/viper-$version-macos-arm64.zip"
if [ -d dist/VIper.app ]; then mv dist/VIper.app "$stage/previous.app"; fi
mv "$app" dist/
mv "$stage/viper-$version-macos-arm64.zip" dist/
echo "Built dist/VIper.app and dist/viper-$version-macos-arm64.zip"
