#!/bin/sh
# Targeted follow-up after moving entry points and standalone test harnesses.
set -eu
cd "$(dirname "$0")/.."
python3 scripts/check-layout.py
cargo fmt --all -- --check
cargo clippy --locked -p moli-os --all-targets -- -D warnings
cargo test --locked -p moli-os -q
cargo run --locked -q -p moli-os -- catalogue check
CARGO_TARGET_DIR=target/ordres-banc cargo test --offline --locked --release \
    --manifest-path tests/benchmarks/ordres-banc/Cargo.toml -j2 --quiet
node --test tests/experiments/ha-multihome-poc/ui.test.mjs \
    tests/experiments/mqtt-live-probe/web-runtime/*.test.mjs
python3 -m unittest discover -s plugins/home-assistant/companion/tests_moli_companion \
    -p test_protocol.py -v
python3 scripts/check-standalone-banks.py
