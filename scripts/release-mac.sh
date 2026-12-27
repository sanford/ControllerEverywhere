#!/usr/bin/env bash
# Builds, signs and notarizes the Mac app, and adds it to the tag's release, with
# what running copies update from. The Windows files have to be there already.
#
#   scripts/release-mac.sh v0.1.0              # and upload it
#   scripts/release-mac.sh v0.1.0 --no-upload  # everything but
#
# Run it on an Apple Silicon Mac that has Awesome Machinery's "Developer ID
# Application" certificate, from the tag's commit. NOTARY_PROFILE names the
# keychain profile that `xcrun notarytool store-credentials` made.
set -euo pipefail
cd "$(dirname "$0")/.."
die() { echo "error: $*" >&2; exit 1; }
team=Q8QUDQ638Y
tag=${1:-}
[[ $tag == v* ]] || die "usage: $0 vX.Y.Z [--no-upload]"
[[ $(uname -m) == arm64 ]] || die "run this on an Apple Silicon Mac"
[[ -z $(git status --porcelain) ]] || die "there are uncommitted changes"
[[ $(git rev-parse HEAD) == $(git rev-parse "$tag^{commit}" 2>/dev/null) ]] || die "this commit isn't $tag"
grep -q "^version = \"${tag#v}\"" Cargo.toml || die "Cargo.toml doesn't say ${tag#v}"

# By its hash, since several certificates can share the name.
identity=$(security find-identity -v -p codesigning | awk "/Developer ID Application: .*\\($team\\)/ {print \$2; exit}")
[[ -n $identity ]] || die "no Developer ID Application certificate for team $team"
SIGN_IDENTITY=$identity TIMESTAMP=1 scripts/bundle-mac.sh
profile=${NOTARY_PROFILE:-lsnet-notary}
# Velopack puts its updater in, signs it, and has Apple notarize it. The ticket
# goes inside, so it opens with no internet too.
SIGN_IDENTITY=$identity NOTARY_PROFILE=$profile scripts/pack-mac.sh target/bundle/ControllerEverywhere.app target/release-mac
app="target/release-mac/ControllerEverywhere.app"
dmg="target/release-mac/ControllerEverywhere.dmg"
package="target/release-mac/ControllerEverywhere-${tag#v}-osx-full.nupkg"
spctl --assess --type execute --verbose "$app"

scripts/dmg-mac.sh "$app" "$dmg"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
codesign --force --timestamp --sign "$identity" "$dmg"
xcrun notarytool submit "$dmg" --keychain-profile "$profile" --wait | tee "$work/notary.txt"
grep -q "status: Accepted" "$work/notary.txt" || die "Apple didn't accept $dmg"
xcrun stapler staple "$dmg"
spctl --assess --type open --context context:primary-signature --verbose "$dmg"
[[ ${2:-} == --no-upload ]] && { echo "$dmg"; exit; }

# What running copies read, to find that there's a newer version: both packages,
# with the Windows one as the workflow uploaded it.
windows="ControllerEverywhere-${tag#v}-full.nupkg"
size=$(gh release view "$tag" --json assets --jq ".assets[] | select(.name == \"$windows\") | .size")
[[ $size -gt 0 ]] || die "the release doesn't have $windows yet"
cat > "$work/updates.json" <<JSON
{
  "version": "${tag#v}",
  "mac": { "name": "$(basename "$package")", "size": $(stat -f %z "$package") },
  "windows": { "name": "$windows", "size": $size }
}
JSON
gh release upload "$tag" "$dmg" "$package" "$work/updates.json" --clobber
echo "$dmg"
