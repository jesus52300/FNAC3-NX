#!/usr/bin/env sh
# Build the environment probe NRO (nro/probe/probe.c).
#
# Usage: ./scripts/build-probe.sh
# Output: dist/probe.nro — copy it to sdmc:/switch/fnac3/probe.nro
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
if [ -z "${DEVKITPRO:-}" ]; then
    echo "DEVKITPRO is not set" >&2
    exit 1
fi
# Git Bash on Windows sees /opt/devkitpro, but the tools live under /c/devkitPro.
if [ ! -d "$DEVKITPRO/devkitA64" ] && [ -d "/c/devkitPro/devkitA64" ]; then
    DEVKITPRO=/c/devkitPro
fi

CC="$DEVKITPRO/devkitA64/bin/aarch64-none-elf-gcc"
OBJCOPY="$DEVKITPRO/devkitA64/bin/aarch64-none-elf-objcopy"
ELF2NRO="$DEVKITPRO/tools/bin/elf2nro"
for tool in "$CC" "$OBJCOPY" "$ELF2NRO"; do
    if [ ! -x "$tool" ]; then
        echo "missing tool: $tool" >&2
        exit 1
    fi
done

OUT="$ROOT/dist"
mkdir -p "$OUT"
"$CC" -specs="$DEVKITPRO/libnx/switch.specs" \
    -march=armv8-a+crc+crypto -mtune=cortex-a57 -mtp=soft -fPIE \
    -O2 -Wall -D__SWITCH__ \
    -I"$DEVKITPRO/libnx/include" -I"$DEVKITPRO/portlibs/switch/include" \
    "$ROOT/nro/probe/probe.c" \
    -L"$DEVKITPRO/libnx/lib" -L"$DEVKITPRO/portlibs/switch/lib" \
    -ldeko3d -lnx -lm -o "$OUT/probe.elf"
"$ELF2NRO" "$OUT/probe.elf" "$OUT/probe.nro"
echo "built: $OUT/probe.nro"
