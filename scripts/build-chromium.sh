#!/bin/bash
# Build the trial version, which shows mail pages with Chromium, into dist/Chromium/Maildown.app: scripts/build-chromium.sh [debug]
# On a Mac with Apple silicon. Needs Rust, the Xcode Command Line Tools, CMake and Ninja.
# Chromium itself (about 140 MB) is downloaded once into target/cef by the cef crate.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0 CEF_PATH="$PWD/target/cef"
mkdir -p "$CEF_PATH"
if [[ "${1:-}" == debug ]]; then kind=debug; else kind=release; set -- --release; fi
[[ $kind == debug ]] && set --
cargo build "$@" --locked --features chromium --target aarch64-apple-darwin
out=target/aarch64-apple-darwin/$kind
framework=$(find "$CEF_PATH" -maxdepth 6 -type d -name "Chromium Embedded Framework.framework" -path "*Release*" | head -1)
[[ -n "$framework" ]] || framework=$(find "$CEF_PATH" -maxdepth 6 -type d -name "Chromium Embedded Framework.framework" | head -1)

name="Maildown"
app="dist/Chromium/$name.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp "$out/maildown" "$app/Contents/MacOS/$name"
cp mac/Info.plist "$app/Contents/"
cp -R mac/icon.icns "$app/Contents/Resources/"
set_key() { /usr/libexec/PlistBuddy -c "Set :$2 $3" "$1" 2>/dev/null || /usr/libexec/PlistBuddy -c "Add :$2 string $3" "$1"; }
plist="$app/Contents/Info.plist"
set_key "$plist" CFBundleName "$name"
set_key "$plist" CFBundleDisplayName "$name"
set_key "$plist" CFBundleExecutable "$name"
set_key "$plist" CFBundleIdentifier local.maildown.cef
# Both versions have the same name. This tells them apart in About Maildown and in Finder.
set_key "$plist" CFBundleShortVersionString "$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$plist") (Chromium)"
# Chromium asks for these when a page looks for nearby security keys.
set_key "$plist" NSBluetoothAlwaysUsageDescription "Used to sign in with a security key or a passkey on a nearby device."

ditto "$framework" "$app/Contents/Frameworks/Chromium Embedded Framework.framework"
# Chromium's own texts, such as menus, in the app's two languages only.
find "$app/Contents/Frameworks/Chromium Embedded Framework.framework" -name "*.lproj" -maxdepth 4 \
  ! -name "en.lproj" ! -name "en_US.lproj" ! -name "zh_CN.lproj" ! -name "zh_TW.lproj" -prune -exec rm -rf {} +
# The notices that Chromium and CEF ask to ship with the app.
credits=$(find "$CEF_PATH" -maxdepth 6 -name CREDITS.html | head -1)
cp "${credits:?CREDITS.html is missing from the CEF download}" "$app/Contents/Resources/Chromium credits.html"
cp mac/LICENSE-CEF.txt "$app/Contents/Resources/CEF license.txt"
for kind in "" " (GPU)" " (Renderer)" " (Plugin)" " (Alerts)"; do
  helper="$app/Contents/Frameworks/$name Helper$kind.app"
  mkdir -p "$helper/Contents/MacOS"
  cp "$out/maildown-helper" "$helper/Contents/MacOS/$name Helper$kind"
  suffix=$(echo "$kind" | tr -d ' ()' | tr '[:upper:]' '[:lower:]')
  p="$helper/Contents/Info.plist"
  cat > "$p" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>$name Helper$kind</string>
<key>CFBundleIdentifier</key><string>local.maildown.cef.helper${suffix:+.$suffix}</string>
<key>CFBundleName</key><string>$name Helper$kind</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>LSUIElement</key><string>1</string>
</dict></plist>
PLIST
  codesign --force --sign - "$helper"
done
find "$app/Contents/Frameworks/Chromium Embedded Framework.framework" -name "*.dylib" -exec codesign --force --sign - {} \;
codesign --force --sign - "$app/Contents/Frameworks/Chromium Embedded Framework.framework"
codesign --force --sign - "$app"
echo "Built $app"
