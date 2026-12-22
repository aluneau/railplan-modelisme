#!/bin/sh
# Add railplan to the applications menu of the current user. Without it, bin/railplan runs from here.
# PREFIX=/usr/local (as root) installs it for everybody.
set -e
cd "$(dirname "$0")"
PREFIX=${PREFIX:-$HOME/.local}
mkdir -p "$PREFIX/bin" "$PREFIX/share"
cp bin/railplan "$PREFIX/bin/"
cp -R share/. "$PREFIX/share/"
command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" || true
echo "installed in $PREFIX (make sure $PREFIX/bin is in your PATH)"
