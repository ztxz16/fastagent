#!/usr/bin/env bash
# Run from the source distribution, with a Rust toolchain and Node.js installed.
set -euo pipefail
cd "$(dirname "$0")/.."
for manifest in Cargo.toml studio/Cargo.toml; do
    cargo fmt --manifest-path "$manifest" --all -- --check
    cargo test --manifest-path "$manifest" --release --locked --all-targets
    cargo clippy --manifest-path "$manifest" --release --locked --all-targets -- -D warnings
done
for script in studio/agent studio/*.sh scripts/*.sh; do bash -n "$script"; done
node --check studio/web/app.js
node --test studio/tests/*.mjs
