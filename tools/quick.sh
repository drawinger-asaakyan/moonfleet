#!/bin/bash
# Быстрая проверка из WSL: тесты и след одиночной кампании, вдвое быстрее check.sh.
# Эталон следа: ~/.cache/moonfleet-trace.txt, обновить: rm этот файл.
cd "$(dirname "$0")/.." || exit 1
export CARGO_TERM_COLOR=never
C=~/.cache; L=$(mktemp -d); REF=$C/moonfleet-trace.txt
cargo fmt
(CARGO_TARGET_DIR=$C/moonfleet-trace cargo run --release --example trace > "$L/trace" 2> "$L/err"
 grep -A9 -E '^(error|warning)' "$L/err" | head -60
 [ -f "$REF" ] || cp "$L/trace" "$REF"
 cmp "$L/trace" "$REF" && echo "след одиночной игры совпал") &
(CARGO_TARGET_DIR=$C/moonfleet-target cargo test "$@" > "$L/test" 2>&1
 grep -E 'FAILED|panicked|^error|test result|^  (left|right)' "$L/test"; sed -n '/^failures:/,$p' "$L/test" | head -40) &
wait
rm -r "$L"
