#!/bin/bash
# Сборка moonfleet.exe из WSL. Нужны rustup-таргет x86_64-pc-windows-gnu и mingw-w64
# (здесь распакован без root в ~/.local/opt/mingw).
set -e
cd "$(dirname "$0")"
M=~/.local/opt/mingw
export PATH="$PATH:$M/bin" LD_LIBRARY_PATH="$M/usr/lib/x86_64-linux-gnu"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/moonfleet-win}"
cargo build -j 3 --release --target x86_64-pc-windows-gnu "$@"
[ $# -gt 0 ] || cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/moonfleet.exe" .
