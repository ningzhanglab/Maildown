#!/bin/bash
# Assemble dist/Maildown.app from a compiled binary: scripts/bundle.sh <binary>
set -euo pipefail
cd "$(dirname "$0")/.."
app=dist/Maildown.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$1" "$app/Contents/MacOS/Maildown"
cp mac/Info.plist "$app/Contents/"
cp -R mac/icon.icns mac/en.lproj mac/zh-Hans.lproj "$app/Contents/Resources/"
