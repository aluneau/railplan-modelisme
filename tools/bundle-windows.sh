#!/bin/bash
# On Windows, in Git Bash: build dist/railplan-<version>-windows.zip, a folder to unpack anywhere.
set -eu
cd "$(dirname "$0")/.."
# with the C library inside: nothing else to install
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked -p railplan --target x86_64-pc-windows-msvc
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf dist/railplan
mkdir -p dist/railplan
cp target/x86_64-pc-windows-msvc/release/railplan.exe LICENSE dist/railplan/
cp -R assets/params assets/examples dist/railplan/
rm -f "dist/railplan-$VERSION-windows.zip"
(cd dist && 7z a -tzip "railplan-$VERSION-windows.zip" railplan > /dev/null)
echo "built dist/railplan-$VERSION-windows.zip"
