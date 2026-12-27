#!/usr/bin/env bash
# Puts the app in a DMG, beside a link to Applications to drag it to:
#
#   scripts/dmg-mac.sh APP DMG
set -euo pipefail
cd "$(dirname "$0")/.."
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
ditto "$1" "$folder/ControllerEverywhere.app"
ln -s /Applications "$folder/Applications"
rm -f "$2"
hdiutil create -quiet -volname ControllerEverywhere -srcfolder "$folder" -format UDZO "$2"
echo "$2"
