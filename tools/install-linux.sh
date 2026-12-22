#!/bin/sh
# Build railplan and install it for the current user on Linux: program, catalogues, icon and menu entry.
# PREFIX=/usr/local (as root) installs it for everybody.
set -e
cd "$(dirname "$0")/.."
PREFIX=${PREFIX:-$HOME/.local}
[ -n "$SKIP_BUILD" ] || cargo build --release --locked -p railplan
install -Dm755 target/release/railplan "$PREFIX/bin/railplan"
mkdir -p "$PREFIX/share/railplan"
cp -R assets/params assets/examples "$PREFIX/share/railplan/"
install -Dm644 assets/icon/railplan.png "$PREFIX/share/icons/hicolor/512x512/apps/railplan.png"
install -Dm644 packaging/linux/railplan.desktop "$PREFIX/share/applications/railplan.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" || true
echo "installed in $PREFIX (make sure $PREFIX/bin is in your PATH)"
