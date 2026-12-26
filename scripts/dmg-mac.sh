#!/usr/bin/env bash
# Puts target/bundle/ControllerEverywhere.app, made by bundle-mac.sh, in a DMG
# beside a link to Applications to drag it to.
set -euo pipefail
cd "$(dirname "$0")/.."
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
ditto target/bundle/ControllerEverywhere.app "$folder/ControllerEverywhere.app"
ln -s /Applications "$folder/Applications"
rm -f target/bundle/ControllerEverywhere.dmg
hdiutil create -quiet -volname ControllerEverywhere -srcfolder "$folder" -format UDZO target/bundle/ControllerEverywhere.dmg
echo target/bundle/ControllerEverywhere.dmg
