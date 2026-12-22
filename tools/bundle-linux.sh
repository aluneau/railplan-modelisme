#!/bin/sh
# On Linux: build dist/railplan-<version>-linux-<machine>.tar.gz, to unpack and run anywhere.
set -e
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NAME=railplan-$VERSION-linux-$(uname -m)
rm -rf dist/railplan
mkdir -p dist
PREFIX="$PWD/dist/railplan" tools/install-linux.sh
# made by the system for its own menu, not ours to give
rm -f dist/railplan/share/applications/mimeinfo.cache
cp LICENSE dist/railplan/
cp packaging/linux/install.sh dist/railplan/install.sh
chmod 755 dist/railplan/install.sh
tar -C dist --owner=0 --group=0 -czf "dist/$NAME.tar.gz" railplan
echo "built dist/$NAME.tar.gz"
