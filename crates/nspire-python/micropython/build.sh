#!/bin/sh
# Builds nspire-micropython, Nspire Desktop's sandboxed MicroPython, from a pinned upstream release.
#
#   micropython/build.sh            fetch (if needed), verify, patch, build -> micropython/out/nspire-micropython
#   micropython/build.sh --offline  never download; the tarball must already be in the cache
#   micropython/build.sh --install DIR   also copy the binary to DIR (packaging, e.g. /app/libexec/nspire-desktop)
#
# Environment:
#   NSPIRE_MICROPYTHON_TARBALL  use this tarball instead of the cache (must match the pinned SHA-256)
#   NSPIRE_MICROPYTHON_CACHE    download cache (default: micropython/dl)
#   JOBS                        parallel make jobs (default 6)
set -eu

VERSION=1.29.0
SHA256=8072f6ad42c0e3bbfca88ed09bf8f1106ce207a39129af920f70081b8f2fe286
URL="https://github.com/micropython/micropython/archive/refs/tags/v$VERSION.tar.gz"

here=$(cd "$(dirname "$0")" && pwd)
offline=0
install_dir=
while [ $# -gt 0 ]; do
    case "$1" in
        --offline) offline=1 ;;
        --install)
            shift
            install_dir=$1
            ;;
        *)
            echo "usage: $0 [--offline] [--install DIR]" >&2
            exit 2
            ;;
    esac
    shift
done

cache=${NSPIRE_MICROPYTHON_CACHE:-$here/dl}
tarball=${NSPIRE_MICROPYTHON_TARBALL:-$cache/micropython-$VERSION.tar.gz}
if [ ! -f "$tarball" ]; then
    if [ "$offline" = 1 ]; then
        echo "missing $tarball (offline build)" >&2
        exit 1
    fi
    mkdir -p "$cache"
    curl -fsSL -o "$tarball.part" "$URL"
    mv "$tarball.part" "$tarball"
fi
echo "$SHA256  $tarball" | sha256sum -c - >/dev/null || {
    echo "checksum mismatch for $tarball" >&2
    exit 1
}

# Fresh tree every time the pin, the patch or the tarball changes; reused otherwise.
src=$here/src/micropython-$VERSION
stamp=$(cat "$here/patches/"*.patch | sha256sum | cut -d' ' -f1)-$SHA256
if [ ! -f "$src/.nspire-stamp" ] || [ "$(cat "$src/.nspire-stamp")" != "$stamp" ]; then
    rm -rf "$src"
    mkdir -p "$here/src"
    tar -xzf "$tarball" -C "$here/src"
    for p in "$here/patches/"*.patch; do
        patch -s -p1 -d "$src" <"$p"
    done
    echo "$stamp" >"$src/.nspire-stamp"
fi

# The names a module offers are collected once: an older build does not see one that this version adds.
config=$(cd "$here" && find nspire cmodules -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)-$stamp
if [ "$(cat "$here/build/.nspire-stamp" 2>/dev/null)" != "$config" ]; then
    rm -rf "${here:?}/build/"*
fi

make -s -C "$src/ports/unix" -j"${JOBS:-6}" \
    VARIANT_DIR="$here/nspire" \
    BUILD="$here/build" \
    USER_C_MODULES="$here/cmodules" \
    PROG=nspire-micropython

echo "$config" >"$here/build/.nspire-stamp"
mkdir -p "$here/out"
cp "$here/build/nspire-micropython" "$here/out/nspire-micropython"
strip "$here/out/nspire-micropython" 2>/dev/null || true
if [ -n "$install_dir" ]; then
    mkdir -p "$install_dir"
    cp "$here/out/nspire-micropython" "$install_dir/"
fi
echo "built $here/out/nspire-micropython (MicroPython $VERSION)"
