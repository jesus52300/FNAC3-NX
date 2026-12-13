#!/usr/bin/env sh
# Build dist/fnac3recomp.nro with devkitA64 + libnx + switch-tools.
#
# Works from Git Bash on Windows, from Linux and from macOS.
# No PowerShell.

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

# 1. Find devkitPro.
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

# 3. Build.
"$MAKE" -C "$ROOT/nro" \
    DEVKITPRO="$DEVKITPRO" DEVKITARM="$DEVKITARM" DEVKITA64="$DEVKITA64" \
    TMP="$TMPW" TEMP="$TMPW" TMPDIR="$TMPW" \
    "$@"

mkdir -p "$ROOT/dist"
cp "$ROOT/nro/fnac3recomp.nro" "$ROOT/dist/fnac3recomp.nro"
echo "built: $ROOT/dist/fnac3recomp.nro"
