#!/bin/sh
# Campagne explicite #148 : ce démarrage complet reste non qualifié.
# Depuis la racine, dans l'image de développement.
set -eu

name='v7_full_demo_configuration_publishes_every_native_state_in_three_topologies'
[ -n "$name" ] || exit 1

cargo build --locked -p moli-os -p moli-master -p moli-module-host
MOLI_V7_BIN_DIR="$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd)"
export MOLI_V7_BIN_DIR

# Do not accept cargo's successful exit for an empty or renamed test filter.
# Assignment propagates any compilation/listing failure under set -e.
listing=$(cargo test --locked -p moli-os --test modules_topologies "$name" -- \
    --list --ignored --exact)
printf '%s\n' "$listing"
if ! printf '%s\n' "$listing" | awk -v expected="$name: test" '
    /: test$/ { total++; if ($0 == expected) matches++ }
    END { exit !(total == 1 && matches == 1) }
'; then
    printf '%s\n' 'Échec : la sélection ignorée exacte doit contenir un seul test de démarrage.' >&2
    exit 1
fi

exec cargo test --locked -p moli-os --test modules_topologies "$name" -- \
    --ignored --exact --nocapture --test-threads=1
