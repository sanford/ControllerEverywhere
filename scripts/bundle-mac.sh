#!/usr/bin/env bash
# Builds "ControllerEverywhere.app" in target/bundle, for this Mac.
#
# SIGN_IDENTITY picks the certificate; the default is the first "Developer ID
# Application" one in the keychain. A steady signature is what lets macOS
# remember the Accessibility permission from one build to the next. With none,
# it's signed ad hoc and macOS will ask again after each build.
#
# OUT is another folder to put it in, so a build to try doesn't replace a release.
#
# PROFILE=dev makes a debug build, which can be told to update from a folder.
#
# TIMESTAMP=1 adds Apple's timestamp, which a release needs.
set -euo pipefail
cd "$(dirname "$0")/.."
profile=${PROFILE:-release}
cargo build --profile "$profile" --locked -p controller-everywhere
app="${OUT:-target/bundle}/ControllerEverywhere.app"
version=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/${profile/#dev/debug}/ControllerEverywhere" "$app/Contents/MacOS/"
cp assets/icon/app.icns "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.controllereverywhere.mac</string>
<key>CFBundleName</key><string>ControllerEverywhere</string>
<key>CFBundleExecutable</key><string>ControllerEverywhere</string>
<key>CFBundleIconFile</key><string>app</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSUIElement</key><true/>
<key>NSBluetoothAlwaysUsageDescription</key><string>To use Bluetooth game controllers.</string>
</dict></plist>
PLIST
identity=${SIGN_IDENTITY:-$(security find-identity -v -p codesigning | awk '/Developer ID Application/ {print $2; exit}')}
stamp=--timestamp=none
[[ -n ${TIMESTAMP:-} ]] && stamp=--timestamp
codesign --force --options runtime "$stamp" --sign "${identity:--}" "$app"
codesign --verify --strict "$app"
echo "$app"
