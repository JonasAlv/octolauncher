#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked

if rg -n "\b(egui|eframe)\b" src/core src/platform >/dev/null 2>&1; then
    echo "ERROR: UI crate reference (egui/eframe) found in UI-free backend (src/core or src/platform):"
    rg -n "\b(egui|eframe)\b" src/core src/platform
    exit 1
fi

echo "All checks passed."
