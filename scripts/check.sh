#!/bin/sh
# Garde-fou unique : format, lints stricts, tests, catalogue, fuites. Lancé dans l'image de dev.
set -eu
mkdir -p clients/web/dist
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked \
    --features moli-master/contract-test,moli-os/v7-image-contract -- -D warnings
# Tests always have the recent storage engine, the image never does: lint its absence too.
cargo clippy --locked -p moli-storage -- -D warnings
# Integration fixtures must use the executables built from this checkout.
cargo build --locked -p moli-os -p moli-master -p moli-module-host
MOLI_V7_BIN_DIR="$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd)"
export MOLI_V7_BIN_DIR
cargo test --workspace --locked -q
cargo build --locked -p moli-master --features contract-test --bin moli-v7-stop-fixture
MOLI_V7_STOP_FIXTURE="$MOLI_V7_BIN_DIR/moli-v7-stop-fixture" \
    cargo test --locked -p moli-master --features contract-test --test lifecycle -q
cargo run -q --locked -p moli-os -- catalogue check plugins
sh scripts/leak-check.sh
