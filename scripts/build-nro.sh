#!/usr/bin/env sh
# Build dist/fnac3recomp.nro with devkitA64 + libnx + switch-tools.
#
# Works from Git Bash on Windows, from Linux and from macOS.
# No PowerShell.

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

# 1. Find devkitPro. An inherited DEVKITPRO may point at an old install
# (devkitPro's installer leaves one behind), so verify it before using it.
if [ -n "${DEVKITPRO:-}" ] && [ ! -d "$DEVKITPRO/libnx" ]; then
    unset DEVKITPRO
fi
if [ -z "${DEVKITPRO:-}" ]; then
    for candidate in /opt/devkitpro "C:/devkitPro" /c/devkitPro "$HOME/devkitPro"; do
        if [ -d "$candidate/libnx" ]; then
            DEVKITPRO=$candidate
            break
        fi
    done
fi
if [ -z "${DEVKITPRO:-}" ] || [ ! -d "$DEVKITPRO/libnx" ]; then
    echo "error: devkitPro with libnx not found." >&2
    echo "Install it from https://devkitpro.org and set DEVKITPRO." >&2
    exit 1
fi

# make wants a Windows-style path, but PATH wants a shell-style path.
DEVKITPRO_SH=$DEVKITPRO
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
        case "$DEVKITPRO" in
            /c/*) DEVKITPRO="C:/${DEVKITPRO#/c/}" ;;
            [A-Za-z]:/*)
                drive=$(echo "$DEVKITPRO" | cut -c1 | tr 'A-Z' 'a-z')
                DEVKITPRO_SH="/$drive/${DEVKITPRO#?:/}"
                ;;
        esac
        ;;
esac

export DEVKITARM="${DEVKITARM:-$DEVKITPRO/devkitARM}"
export DEVKITA64="${DEVKITA64:-$DEVKITPRO/devkitA64}"

# 2. Tools.
MAKE=make
if [ -x "$DEVKITPRO_SH/msys2/usr/bin/make.exe" ]; then
    MAKE="$DEVKITPRO_SH/msys2/usr/bin/make.exe"
    PATH="$DEVKITPRO_SH/msys2/usr/bin:$PATH"
fi
PATH="$DEVKITPRO_SH/tools/bin:$DEVKITPRO_SH/devkitA64/bin:$PATH"
export PATH

# Windows compilers look for their temporary files in C:\Windows unless these
# are set. Use the user's temp folder instead.
if [ -n "${TEMP:-}" ]; then
    TMPW=$TEMP
elif [ -n "${TMP:-}" ]; then
    TMPW=$TMP
else
    TMPW=${TMPDIR:-/tmp}
fi
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
        if command -v cygpath >/dev/null 2>&1; then
            TMPW=$(cygpath -m "$TMPW")
        else
            case "$TMPW" in
                /*) TMPW="C:/${TMPW#/}" ;;
            esac
        fi
        ;;
esac

# 3. Build the Rust game runtime for the Switch CPU (no_std staticlib).
#
# The host toolchain must be nightly with rust-src. On Windows machines that
# have no MSVC linker, set FNAC_CARGO="cargo +nightly-x86_64-pc-windows-gnu".
CARGO_BIN=${FNAC_CARGO:-cargo +nightly}
if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo is not on PATH. Install Rust: https://rustup.rs" >&2
    exit 1
fi
if ! $CARGO_BIN -Z help >/dev/null 2>&1; then
    echo "error: a nightly Rust toolchain with rust-src is required." >&2
    echo "       rustup toolchain install nightly && rustup component add rust-src --toolchain nightly" >&2
    exit 1
fi

cd "$ROOT"
# The NRO links with -fPIE; a static Rust relocation model keeps the compiler
# from emitting dynamic relocations into .text.
# fnac-runtime is not a member of the PC workspace (it is no_std), so build it
# by manifest. CARGO_TARGET_DIR keeps the output in the repo target folder.
RUSTFLAGS="-C relocation-model=static -C target-cpu=cortex-a57" \
CARGO_TARGET_DIR="$ROOT/target" \
$CARGO_BIN build --release --manifest-path "$ROOT/crates/fnac-runtime/Cargo.toml" \
    --target aarch64-unknown-none \
    -Z build-std=core,alloc \
    -Z build-std-features=compiler-builtins-mem
RUSTLIB="$ROOT/target/aarch64-unknown-none/release/libfnac_runtime.a"
if [ ! -f "$RUSTLIB" ]; then
    echo "error: the Rust runtime did not build: $RUSTLIB" >&2
    exit 1
fi
echo "rust: $RUSTLIB"

# 4. Build the NRO.
"$MAKE" -C "$ROOT/nro" \
    DEVKITPRO="$DEVKITPRO" DEVKITARM="$DEVKITARM" DEVKITA64="$DEVKITA64" \
    RUSTLIB="$RUSTLIB" \
    TMP="$TMPW" TEMP="$TMPW" TMPDIR="$TMPW" \
    "$@"

mkdir -p "$ROOT/dist"
cp "$ROOT/nro/fnac3recomp.nro" "$ROOT/dist/fnac3recomp.nro"
# The runtime reads game.fnac from the SD card. A new NRO with an old
# game.fnac uses wrong expression indexes, so keep the pair together.
if [ -f "$ROOT/work/game.fnac" ]; then
    mkdir -p "$ROOT/dist/sd/switch/fnac3"
    cp "$ROOT/work/game.fnac" "$ROOT/dist/sd/switch/fnac3/game.fnac"
fi
echo "built: $ROOT/dist/fnac3recomp.nro"
