#!/usr/bin/env bash
# Keep paths of the host and the SDK out of compiler diagnostics in the package.
set -euo pipefail
cd "$(dirname "$0")/.."
registry="${CARGO_HOME:-$HOME/.cargo}"
# CXX-Qt runs rcc with an empty environment. Use the timestamp-free Qt
# resource format so the generated qmldir never embeds the build time.
export CXX_QT_AUTORCC_OPTIONS="--format-version=1:--no-zstd"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$registry=/rust-cache --remap-path-prefix=$HOME=/builder"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$registry=/rust-cache -ffile-prefix-map=$HOME=/builder"
sdk="$("${QMAKE:-qmake6}" -query QT_INSTALL_PREFIX)"
export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME=/builder -ffile-prefix-map=$registry=/rust-cache -ffile-prefix-map=$sdk=/qt"
if command -v ld.lld >/dev/null; then
    export RUSTFLAGS="$RUSTFLAGS -C link-arg=-fuse-ld=lld"
fi
cargo build --locked --release --features desktop -p genvirtual-dj
