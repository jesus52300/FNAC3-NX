#!/usr/bin/env sh
# Build and run the decompiler. Pass your own EXE path and options.
#
#   ./scripts/decompile.sh "original game/Five Nights at Candy's 3.exe" --preview 2

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo is not on PATH. Install Rust: https://rustup.rs" >&2
    exit 1
fi

cargo build --release --bin fnac-decompile
exec cargo run --quiet --release --bin fnac-decompile -- "$@"
