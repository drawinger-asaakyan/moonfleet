#!/bin/bash
# Сборка moonfleet под Linux (x86_64, glibc). Кладёт игру рядом с этим файлом.
# Собранное на Ubuntu 22.04 идёт и на более новых системах.
set -e
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/moonfleet-linux}"
cargo build -j 3 --release "$@"
[ $# -gt 0 ] || cp "$CARGO_TARGET_DIR/release/moonfleet" .
