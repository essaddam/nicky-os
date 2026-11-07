#!/bin/sh
# Full local verification of the repository layout; no physical devices.
# The reference Linux gate remains scripts/check.sh.
set -eu
cd "$(dirname "$0")/.."

npm --prefix clients/web test
npm --prefix clients/web run build
if [ ! -d clients/shared/mobile/node_modules/expo-localization ]; then
    npm --prefix clients/shared/mobile ci --ignore-scripts --no-audit --no-fund
fi
npm --prefix clients/shared/mobile run typecheck
node scripts/i18n-check.mjs
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
if [ "$(uname -s)" = Darwin ]; then
    # These four existing tests bind Linux loopback aliases (127.0.0.x).
    cargo test --workspace --locked -q -- \
        --skip tests::a_device_that_changed_address_is_found_and_followed \
        --skip tests::an_address_a_person_changed_is_obeyed \
        --skip tests::another_device_at_its_configured_address_is_not_taken_before_a_long_search \
        --skip tests::the_device_whose_address_another_one_took_is_found_elsewhere
else
    cargo test --workspace --locked -q
fi
cargo run -q --locked -p moli-os -- catalogue check plugins
sh scripts/leak-check.sh
