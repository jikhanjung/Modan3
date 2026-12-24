#!/usr/bin/env bash
# Builds both GUI prototypes for this OS and packs them into one archive.
# Usage: prototypes/package.sh VERSION OUT_DIR
set -euo pipefail

version=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
cd "$(dirname "$0")"

case "$(uname -s)" in
  Linux) platform=linux-x64 targets=(x86_64-unknown-linux-gnu) ;;
  Darwin) platform=macos-universal targets=(aarch64-apple-darwin x86_64-apple-darwin) ;;
  MINGW* | MSYS*) platform=windows-x64 targets=(x86_64-pc-windows-msvc) ;;
  *) echo "unknown OS: $(uname -s)" >&2; exit 1 ;;
esac
# Without this the .exe needs the Visual C++ runtime installed.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static"
export MACOSX_DEPLOYMENT_TARGET=12.0

name=Modan3-prototypes-v$version-$platform
stage=$(mktemp -d)/$name
mkdir -p "$stage"
cp TESTING.md "$stage/README.txt"
cp ../LICENSE "$stage/LICENSE.txt"
cp fonts/OFL.txt "$stage/LICENSE-IBM-Plex.txt"

# An ad-hoc signature, not a notarized one: Apple silicon refuses to run unsigned code.
mac_app() { # APP BINARY...
  local app=$1 bundle="$stage/Modan3 $1 prototype.app"
  shift
  mkdir -p "$bundle/Contents/MacOS"
  lipo -create "$@" -output "$bundle/Contents/MacOS/modan3-$app"
  cat > "$bundle/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>modan3-$app</string>
  <key>CFBundleIdentifier</key><string>local.modan3.prototype.$app</string>
  <key>CFBundleName</key><string>Modan3 $app prototype</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version%%-*}</string>
  <key>CFBundleVersion</key><string>${version%%-*}</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
  plutil -lint "$bundle/Contents/Info.plist"
  codesign --force --sign - "$bundle"
  codesign --verify --strict "$bundle"
}

for app in egui tauri; do
  built=()
  for target in "${targets[@]}"; do
    rustup target add "$target"
    (cd "$app" && cargo build --release --locked --target "$target")
    built+=("$app/target/$target/release/modan3-proto-$app")
  done
  case $platform in
    macos-*) mac_app "$app" "${built[@]}" ;;
    windows-*) cp "${built[0]}.exe" "$stage/modan3-$app.exe" ;;
    linux-*) cp "${built[0]}" "$stage/modan3-$app" ;;
  esac
done

cd "$(dirname "$stage")"
case $platform in
  macos-*) ditto -c -k --keepParent "$name" "$out/$name.zip" ;;
  windows-*) 7z a -tzip "$out/$name.zip" "$name" ;;
  linux-*) tar -czf "$out/$name.tar.gz" "$name" ;;
esac
ls -l "$out"
