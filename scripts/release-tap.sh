#!/usr/bin/env bash
# Puts a published release in the Homebrew tap, github.com/sanford/homebrew-tap:
#
#   scripts/release-tap.sh v0.4.0               # and push it
#   scripts/release-tap.sh v0.4.0 --local FILE  # only write the cask to FILE
#
# Run it once the release is published, since the cask names its download.
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${1:-}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "usage: $0 vX.Y.Z [--local FILE]" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# What people download, not what's on this Mac.
curl -q --fail --silent --show-error --location --output "$work/app.dmg" "https://github.com/sanford/ControllerEverywhere/releases/download/$tag/ControllerEverywhere.dmg"
spctl --assess --type open --context context:primary-signature "$work/app.dmg"
sha=$(shasum -a 256 "$work/app.dmg" | cut -d' ' -f1)
write() { sed -e "s/@VERSION@/${tag#v}/" -e "s/@SHA@/$sha/" packaging/homebrew/controllereverywhere.rb > "$1"; }
if [[ ${2:-} == --local ]]; then
    write "${3:?--local takes a file}"
    exit
fi
gh repo clone sanford/homebrew-tap "$work/tap" -- --quiet
mkdir -p "$work/tap/Casks"
write "$work/tap/Casks/controllereverywhere.rb"
git -C "$work/tap" add Casks/controllereverywhere.rb
git -C "$work/tap" diff --cached --quiet && { echo "the tap already has $tag"; exit; }
git -C "$work/tap" commit -q -m "controllereverywhere ${tag#v}"
git -C "$work/tap" push -q origin HEAD
echo "brew install --cask sanford/tap/controllereverywhere is $tag"
