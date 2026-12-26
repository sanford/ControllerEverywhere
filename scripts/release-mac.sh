#!/usr/bin/env bash
# Builds, signs and notarizes the Mac app, and adds it to the tag's release.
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
app="target/bundle/Controller Everywhere.app"
zip="target/bundle/ControllerEverywhere-macOS-arm64.zip"

rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
xcrun notarytool submit "$zip" --keychain-profile "${NOTARY_PROFILE:-lsnet-notary}" --wait | tee target/bundle/notary.txt
grep -q "status: Accepted" target/bundle/notary.txt || die "Apple didn't accept it"
# The ticket goes inside the app, so it opens with no internet too.
xcrun stapler staple "$app"
spctl --assess --type execute --verbose "$app"
rm "$zip"
ditto -c -k --keepParent "$app" "$zip"
[[ ${2:-} == --no-upload ]] || gh release upload "$tag" "$zip" --clobber
echo "$zip"
