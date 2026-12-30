#!/bin/bash
# Builds out/release/Kaito-<version>.dmg on a Mac: one Kaito.app for Apple and Intel chips. tools/pack-mac.sh x.y.z
# Needs Rust, the .NET 10 SDK, Node.js, cmake and the Xcode command line tools.
set -euo pipefail
version=${1:?version, like 2.3.0}; [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version must be x.y.z"; exit 1; }
cd "$(dirname "$0")/.."
# the app compares its own version with the newest release
grep -q "^version = \"$version\"" kaito-notch/Cargo.toml || { echo "kaito-notch/Cargo.toml has another version than $version"; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=14.0 # the .NET 10 backend needs macOS 14
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"$'\x1f'"--remap-path-prefix=$PWD=kaito" # keeps the builder's folders out
app=out/release/mac/Kaito.app; res=$app/Contents/Resources
rm -rf out/release/mac; mkdir -p "$app/Contents/MacOS" "$res/licenses"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked --manifest-path kaito-notch/Cargo.toml --target aarch64-apple-darwin --target x86_64-apple-darwin
lipo -create -output "$app/Contents/MacOS/Kaito" kaito-notch/target/{aarch64,x86_64}-apple-darwin/release/kaito
for chip in arm64 x64; do dotnet publish core/src/Kaito.Core -c Release -r osx-$chip -o out/core-$chip; done
lipo -create -output "$res/Kaito.Core" out/core-arm64/Kaito.Core out/core-x64/Kaito.Core
bash tools/mac-media.sh; cp -R out/mediaremote "$res/"

for part in agents chat; do
  rsync -a --exclude node_modules --exclude fixtures --exclude '*.test.mjs' "$part" "$res/"
done
# Runtime packages only; Claude Code itself comes from the user's own install.
(cd "$res/agents" && npm ci --omit=dev --omit=optional --no-audit --no-fund)
cp assets/kaito.icns LICENSE "$res/"; cp kaito-notch/ui/fonts/OFL-*.txt "$res/licenses/"
cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>quest.jcd.kaito</string>
  <key>CFBundleName</key><string>Kaito</string>
  <key>CFBundleExecutable</key><string>Kaito</string>
  <key>CFBundleIconFile</key><string>kaito</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
  <key>NSAppleEventsUsageDescription</key><string>Kaito asks macOS to restart or shut down when you press those buttons.</string>
</dict></plist>
EOF
plutil -lint "$app/Contents/Info.plist"

# Ad hoc: there is no Apple developer account, so macOS asks the user to allow Kaito once.
for f in "$res/mediaremote/MediaRemoteAdapter.framework" "$res/Kaito.Core" "$app"; do codesign --force --sign - "$f"; done
codesign --verify --deep --strict "$app"
for f in "$app/Contents/MacOS/Kaito" "$res/Kaito.Core" "$res/mediaremote/MediaRemoteAdapter.framework/MediaRemoteAdapter"; do
  lipo "$f" -verify_arch arm64 x86_64 || { echo "not for both chips: $f"; exit 1; }
done
ln -s /Applications out/release/mac/Applications
hdiutil create -quiet -ov -volname Kaito -srcfolder out/release/mac -format UDZO "out/release/Kaito-$version.dmg"
du -sh "$app" "out/release/Kaito-$version.dmg"
