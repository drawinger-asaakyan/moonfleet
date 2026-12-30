#!/bin/bash
# Полная проверка из WSL: формат, тесты, clippy, сборка moonfleet.exe. Идут параллельно.
# Из Windows: wsl -d Ubuntu -- bash -l ./tools/check.sh
cd "$(dirname "$0")/.." || exit 1
export CARGO_TERM_COLOR=never
C=~/.cache; L=$(mktemp -d)
cargo fmt
(CARGO_TARGET_DIR=$C/moonfleet-target cargo test -j 3 > "$L/test" 2>&1; echo "test exit $?" >> "$L/test") &
(CARGO_TARGET_DIR=$C/moonfleet-clippy cargo clippy -j 3 --all-targets -- -D warnings > "$L/clippy" 2>&1; echo "clippy exit $?" >> "$L/clippy") &
(bash build-windows.sh > "$L/win" 2>&1; echo "win exit $?" >> "$L/win") &
wait
grep -hE 'FAILED|panicked|error|test result|exit' "$L/test"
grep -A12 -E '^(error|warning)' "$L/clippy" | head -70; tail -1 "$L/clippy"
grep -hE 'error|exit|cannot|denied|busy' "$L/win"
bad=$(cat "$L"/* | grep -cE '^(test|clippy|win) exit [1-9]')
rm -r "$L"; [ "$bad" = 0 ]
