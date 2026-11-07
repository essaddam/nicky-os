#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
export RUSTUP_TOOLCHAIN=1.99.1
export CARGO_BUILD_JOBS=2
export CARGO_TARGET_DIR="$PWD/target/music-engine-poc"
manifest=tests/experiments/music-engine-poc/Cargo.toml
cargo fmt --manifest-path "$manifest" -- --check
cargo clippy --manifest-path "$manifest" --all-targets -j 2 -- -D warnings
cargo test --manifest-path "$manifest" -j 2
cargo run --manifest-path "$manifest" -j 2 -- demo
