# Image de dev : toolchain Rust complète, aucune installation locale requise.
# Version exacte : une image flottante change clippy sous nos pieds (#180).
# Monter de version = changer cette ligne et repasser scripts/check.sh.
FROM rust:1.100.0-alpine
# Node utilise l'ICU système d'Alpine, dont les données par défaut sont anglaises.
# git : leak-check ne lit que ce que git suivrait (#187). Le dépôt monté sur /src
# appartient à l'hôte, d'où safe.directory. Un worktree monté seul reste en mode
# de secours find/grep : son .git pointe vers un chemin de l'hôte, absent ici.
RUN apk add --no-cache musl-dev nodejs npm icu-data-full git && rustup component add clippy rustfmt \
    && git config --global --add safe.directory /src
RUN node -e "const assert = require('node:assert/strict'); for (const format of [Intl.DateTimeFormat, Intl.NumberFormat]) assert.deepEqual(format.supportedLocalesOf(['fr', 'en']), ['fr', 'en']);"
COPY plugins/overkiz/test-fixtures/package*.json /opt/moli-mqtt-test/
RUN npm ci --prefix /opt/moli-mqtt-test --ignore-scripts --omit=dev
ENV MOLI_MQTT_TEST_AEDES=/opt/moli-mqtt-test/node_modules/aedes/aedes.js
ENV CARGO_TARGET_DIR=/target
WORKDIR /src
