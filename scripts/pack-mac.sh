#!/usr/bin/env bash
# Packs the app that bundle-mac.sh made with Velopack, which puts its updater
# inside and signs it all again:
#
#   scripts/pack-mac.sh APP FOLDER
#
# FOLDER gets ControllerEverywhere.app, for the DMG, and the package that running
# copies update from. With NOTARY_PROFILE, a keychain profile that `xcrun
# notarytool store-credentials` made, Apple notarizes the app too.
set -euo pipefail
cd "$(dirname "$0")/.."
app=$1 out=$2
version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")
identity=${SIGN_IDENTITY:-$(security find-identity -v -p codesigning | awk '/Developer ID Application/ {print $2; exit}')}
# The same version as in .github/workflows/release.yml, in a folder of its own.
tools=$PWD/target/vpk-1.2.161
[[ -x $tools/vpk ]] || dotnet tool install vpk --tool-path "$tools" --version 1.2.161 >/dev/null
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Nothing extra is allowed to it, as bundle-mac.sh signs it. Velopack would
# otherwise add what .NET programs need.
cat > "$work/none.entitlements" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict/></plist>
PLIST
notary=()
[[ -n ${NOTARY_PROFILE:-} ]] && notary=(--notaryProfile "$NOTARY_PROFILE")
DOTNET_ROLL_FORWARD=LatestMajor "$tools/vpk" pack --packId ControllerEverywhere --packVersion "$version" \
    --packTitle ControllerEverywhere --packDir "$app" --mainExe ControllerEverywhere --outputDir "$work/out" --noInst \
    --signAppIdentity "$identity" --signEntitlements "$work/none.entitlements" --signDisableDeep ${notary[@]+"${notary[@]}"}
mkdir -p "$out"
package="ControllerEverywhere-$version-osx-full.nupkg"
rm -rf "$out/ControllerEverywhere.app" "$out"/*.nupkg
ditto -x -k "$work/out/ControllerEverywhere-osx-Portable.zip" "$out"
cp "$work/out/$package" "$out/"
# What people get, both ways: whole, and with what the updater needs.
ditto -x -k "$out/$package" "$work/check"
# It has links as files that say where to, and doesn't say what's a program. The
# updater makes the links, and lets every file be run.
find "$work/check" -type f -exec chmod 755 {} +
find "$work/check" -name '*.__symlink' | while read -r f; do
    ln -s "$(cat "$f")" "${f%.__symlink}" && rm "$f"
done
for a in "$out/ControllerEverywhere.app" "$work/check/lib/app"; do
    codesign --verify --deep --strict "$a"
    [[ -x $a/Contents/MacOS/UpdateMac ]] || { echo "error: no updater in $a" >&2; exit 1; }
    [[ -z ${NOTARY_PROFILE:-} ]] || xcrun stapler validate "$a" >/dev/null
done
echo "$out/$package"
