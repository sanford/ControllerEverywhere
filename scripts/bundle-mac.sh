#!/usr/bin/env bash
# Builds "Controller Controller.app" in target/bundle, for this Mac.
#
# SIGN_IDENTITY picks the certificate; the default is the first "Developer ID
# Application" one in the keychain. A steady signature is what lets macOS
# remember the Accessibility permission from one build to the next. With none,
# it's signed ad hoc and macOS will ask again after each build.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -p controller-controller
app="target/bundle/Controller Controller.app"
version=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/controller-controller "$app/Contents/MacOS/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.controllercontroller.app</string>
<key>CFBundleName</key><string>Controller Controller</string>
<key>CFBundleExecutable</key><string>controller-controller</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSUIElement</key><true/>
<key>NSBluetoothAlwaysUsageDescription</key><string>To use Bluetooth game controllers.</string>
</dict></plist>
PLIST
identity=${SIGN_IDENTITY:-$(security find-identity -v -p codesigning | awk '/Developer ID Application/ {print $2; exit}')}
codesign --force --options runtime --timestamp=none --sign "${identity:--}" "$app"
codesign --verify --strict "$app"
echo "$app"
