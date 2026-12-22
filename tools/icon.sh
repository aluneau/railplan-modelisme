#!/bin/sh
# Draw the icon again (macOS): assets/icon/railplan.icns for the Mac, railplan.png for the window and Linux.
set -e
cd "$(dirname "$0")/.."
TMP=$(mktemp -d)
SET="$TMP/railplan.iconset"
mkdir "$SET"
swiftc -o "$TMP/icon" tools/icon.swift
for s in 16 32 128 256 512; do
  "$TMP/icon" "$SET/icon_${s}x${s}.png" $s
  "$TMP/icon" "$SET/icon_${s}x${s}@2x.png" $((s * 2))
done
iconutil -c icns -o assets/icon/railplan.icns "$SET"
cp "$SET/icon_256x256@2x.png" assets/icon/railplan.png
cp "$SET/icon_128x128.png" "$SET/icon_32x32.png" "$TMP"
rm -r "$SET"
echo "$TMP"
