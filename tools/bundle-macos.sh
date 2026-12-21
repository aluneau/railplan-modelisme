#!/bin/sh
# Build dist/railplan.app (release binary + bundled XTrackCAD catalogues).
set -e
HERE=$(cd "$(dirname "$0")/.." && pwd)
cd "$HERE"
cargo build --release -p railplan
APP=dist/railplan.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/railplan "$APP/Contents/MacOS/railplan"
cp -R assets/params "$APP/Contents/Resources/params"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>railplan</string>
  <key>CFBundleDisplayName</key><string>railplan</string>
  <key>CFBundleIdentifier</key><string>org.railplan.app</string>
  <key>CFBundleExecutable</key><string>railplan</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
echo "built $APP"
