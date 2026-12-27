#!/usr/bin/env bash
# Has a debug build update itself for real, from a folder: once to a version that
# works, and once to one that ends as it starts, which has to be put back. It
# all happens in a home folder of its own, sends nothing to the computer, and
# leaves a running copy alone.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
# Beneath the real one, since the updater has to be on the app's own disk.
home=$(mktemp -d "$HOME/.ce-try-update.XXXXXX")
tree=$home/tree
trap 'pkill -f "$home" || true; git worktree remove --force "$tree" 2>/dev/null || true; rm -rf "$home"' EXIT
git worktree add -q --detach "$tree"
# As the files are now, committed or not.
rsync -a --delete --exclude .git --exclude target ./ "$tree/"
ln -s "$(cd target && pwd -P)" "$tree/target"
was=$(grep -m1 '^version = ' Cargo.toml)
make() { # VERSION FOLDER
    sed -i '' "s/^version = .*/version = \"$1\"/" "$tree/Cargo.toml"
    (cd "$tree" && cargo update -q --workspace --offline && PROFILE=dev OUT="$home/made" scripts/bundle-mac.sh >/dev/null && scripts/pack-mac.sh "$home/made/ControllerEverywhere.app" "$2" >/dev/null)
    local package="ControllerEverywhere-$1-osx-full.nupkg"
    echo "{\"version\":\"$1\",\"mac\":{\"name\":\"$package\",\"size\":$(stat -f %z "$2/$package")}}" > "$2/updates.json"
}
make 90.0.0 "$home/old"
make 90.1.0 "$home/good"
sed -i '' 's/^    ce_platform::prepare();$/    std::process::exit(3);/' "$tree/crates/app/src/main.rs"
make 90.1.0 "$home/bad"
echo "built (from $was)"
try() { # FEED EXPECTED
    local me=$home/$1-home
    local app=$me/Applications/ControllerEverywhere.app ours="$me/Library/Application Support/ControllerEverywhere"
    mkdir -p "$me/Applications" "$me/tmp" "$ours"
    ditto "$home/old/ControllerEverywhere.app" "$app"
    echo '{}' > "$ours/settings.json"
    open -n --env HOME="$me" --env TMPDIR="$me/tmp" --env CE_UPDATE_FROM="$home/$1" "$app"
    for _ in $(seq 90); do
        sleep 1
        grep -q "$2" "$ours/update.log" 2>/dev/null && break
    done
    cat "$ours/update.log" || true
    grep -q "$2" "$ours/update.log"
    sleep 5
    pgrep -f "^$app/Contents/MacOS/ControllerEverywhere\$" >/dev/null || { echo "error: it isn't running" >&2; exit 1; }
    [[ $("$app/Contents/MacOS/ControllerEverywhere" --version) == "$3" ]] || { echo "error: it isn't $3" >&2; exit 1; }
    [[ ! -e "$ours/update-trying" ]] || { echo "error: still being tried" >&2; exit 1; }
    codesign --verify --deep --strict "$app"
    pkill -f "$me" || true
    echo "ok: $1, and $3 is running"
}
try good 'updated from 90.0.0 to 90.1.0' 90.1.0
try bad '90.0.0 is back' 90.0.0
