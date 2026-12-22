#!/bin/sh
# Build dist/railplan.app (release binary + bundled XTrackCAD catalogues).
# UNIVERSAL=1: for both Apple silicon and Intel (needs both Rust targets).
# ZIP=1: also make dist/railplan-<version>-macos.zip.
set -e
HERE=$(cd "$(dirname "$0")/.." && pwd)
cd "$HERE"
export MACOSX_DEPLOYMENT_TARGET=11.0
if [ -n "$UNIVERSAL" ]; then
  cargo build --release --locked -p railplan --target aarch64-apple-darwin --target x86_64-apple-darwin
else
  cargo build --release --locked -p railplan
fi
APP=dist/railplan.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
if [ -n "$UNIVERSAL" ]; then
  lipo -create -output "$APP/Contents/MacOS/railplan" \
    target/aarch64-apple-darwin/release/railplan target/x86_64-apple-darwin/release/railplan
else
  cp target/release/railplan "$APP/Contents/MacOS/railplan"
fi
cp -R assets/params assets/examples "$APP/Contents/Resources/"
cp assets/icon/railplan.icns "$APP/Contents/Resources/railplan.icns"
cp LICENSE "$APP/Contents/Resources/LICENSE"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# a number of its own for each build: macOS keeps what it knew of an application whose number is the same
BUILD=$(date +%Y%m%d.%H%M)
# LSRequiresNativeExecution: on Apple silicon, never the Intel half, which macOS 28 will not run there
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>railplan</string>
  <key>CFBundleDisplayName</key><string>railplan</string>
  <key>CFBundleIdentifier</key><string>org.railplan.app</string>
  <key>CFBundleExecutable</key><string>railplan</string>
  <key>CFBundleIconFile</key><string>railplan</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSRequiresNativeExecution</key><true/>
</dict></plist>
PLIST
# signed without an Apple account: enough to run, not to skip the first-launch warning
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
# Finder remembers the icon of the application that was here before: have it look again
touch "$APP"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
[ -x "$LSREGISTER" ] && "$LSREGISTER" -f "$APP" || true
echo "built $APP"
if [ -n "$ZIP" ]; then
  # ditto keeps the signature and the permissions
  ditto -c -k --keepParent "$APP" "dist/railplan-$VERSION-macos.zip"
  echo "built dist/railplan-$VERSION-macos.zip"
fi
