#!/usr/bin/env bash
# Builds the Flatpak from the files here instead of a released tag, installs it for this user, and
# starts it. Needs flatpak, flatpak-builder and a screen (such as xvfb-run).
#
#     flatpak.sh <empty working folder> [package_check]
#
# SKIP_BUILD=1 only repeats the checks with what is installed.
set -euo pipefail
ID=com.neosubhamoy.neodlp
REPO=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mkdir -p "$1" && cd "$1" && pwd)
TOOL=${2:+$(realpath "$2")}

cp "$REPO/flatpak/cargo-sources.json" "$WORK/"
python3 - "$REPO" "$WORK/$ID.yml" <<'PY'
import re, sys
repo, out = sys.argv[1:]
manifest = open(f"{repo}/flatpak/com.neosubhamoy.neodlp.yml").read()
source = re.compile(r"      - type: git\n        url: \S+neosubhamoy/neodlp\.git\n        tag: .*\n        commit: .*\n")
skip = "".join(f"          - {name}\n" for name in (".git", "node_modules", "extension", "website", "src-tauri/target", "src-tauri/binaries"))
manifest, count = source.subn(lambda _: f"      - type: dir\n        path: {repo}\n        skip:\n{skip}", manifest)
assert count == 1, "the app's own source was not found"
open(out, "w").write(manifest)
PY

cd "$WORK"
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
[ -n "${SKIP_BUILD:-}" ] || flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --force-clean --install build "$ID.yml"

echo "== Use the app"
flatpak run "$ID" > app.log 2>&1 &
APP=$!
sleep 20
CODE=0
kill -0 $APP || { echo "::error::The app ended by itself"; CODE=1; }
flatpak kill "$ID" || true
cat app.log
# The app copies its yt-dlp to where it can be updated.
test -x ~/.var/app/$ID/data/yt-dlp/yt-dlp || { echo "::error::yt-dlp was not installed"; CODE=1; }
for PROGRAM in ffmpeg ffprobe aria2c deno; do
    case $PROGRAM in ff*) VERSION=-version ;; *) VERSION=--version ;; esac
    flatpak run --command=$PROGRAM "$ID" $VERSION > version.txt || { echo "::error::$PROGRAM doesn't run"; CODE=1; }
    head -n 1 version.txt
done
if [ -n "$TOOL" ]; then
    echo "== Play a video with mpv"
    # Inside, only the app's own folder is the same place.
    DIR=~/.var/app/$ID/cache/check
    mkdir -p "$DIR"
    cp "$TOOL" "$DIR/package_check"
    chmod +x "$DIR/package_check"
    flatpak run --command=sh "$ID" -c "cd '$DIR' &&
        ffmpeg -y -loglevel error -f lavfi -i testsrc2=size=640x360:rate=30:duration=6 clip.mkv &&
        ./package_check play '$DIR/clip.mkv'" || { echo "::error::The preview doesn't work"; CODE=1; }
    echo "== Make a PO token"
    flatpak run --command="$DIR/package_check" "$ID" token || { echo "::error::There is no PO token"; CODE=1; }
fi
exit $CODE
