# Image de dev : toolchain Rust complète, aucune installation locale requise.
# Version exacte : une image flottante change clippy sous nos pieds (#180).
# Monter de version = changer cette ligne et repasser scripts/check.sh.
FROM rust:1.100.0-alpine
# Node utilise l'ICU système d'Alpine, dont les données par défaut sont anglaises.
RUN apk add --no-cache musl-dev nodejs npm icu-data-full && rustup component add clippy rustfmt
RUN node -e "const assert = require('node:assert/strict'); for (const format of [Intl.DateTimeFormat, Intl.NumberFormat]) assert.deepEqual(format.supportedLocalesOf(['fr', 'en']), ['fr', 'en']);"
COPY plugins/overkiz/test-fixtures/package*.json /opt/moli-mqtt-test/
RUN npm ci --prefix /opt/moli-mqtt-test --ignore-scripts --omit=dev
ENV MOLI_MQTT_TEST_AEDES=/opt/moli-mqtt-test/node_modules/aedes/aedes.js
ENV CARGO_TARGET_DIR=/target
WORKDIR /src
