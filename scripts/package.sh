#!/usr/bin/env sh
# One-stop build: decompile your own copy of the game, build the NRO, and put
# the files the Switch needs into dist/sd/switch/fnac3/.
#
#   ./scripts/package.sh "original/Five Nights at Candy's 3/Five Nights at Candy's 3.exe"
#
# No game data enters this repository: work/ and dist/ are ignored by git.

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
EXE=${1:-}
if [ -z "$EXE" ]; then
    echo "usage: $0 <path to Five Nights at Candy's 3.exe>" >&2
    exit 2
fi
if [ ! -f "$EXE" ]; then
    echo "error: no such file: $EXE" >&2
    exit 2
fi

cd "$ROOT"
./scripts/decompile.sh "$EXE" --out work
./scripts/build-nro.sh

SD="$ROOT/dist/sd/switch/fnac3"
mkdir -p "$SD"
cp "$ROOT/dist/fnac3recomp.nro" "$SD/fnac3recomp.nro"
cp "$ROOT/work/game.fnac" "$SD/game.fnac"
cp "$ROOT/work/assets.fnac" "$SD/assets.fnac"
if [ -f "$ROOT/work/sounds.fnac" ]; then
    cp "$ROOT/work/sounds.fnac" "$SD/sounds.fnac"
fi

echo
echo "ready: $SD"
echo "copy the folder contents to sdmc:/switch/fnac3/ on the SD card"
echo "(or into Eden's virtual SD folder), then start fnac3recomp.nro"
