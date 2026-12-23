# syntax=docker/dockerfile:1
# Release image: static musl binary with the dashboard embedded, on scratch.

FROM node:24-alpine AS web
WORKDIR /clients/web
COPY clients/web/package.json clients/web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY clients/web/ ./
# Keep the repository layout for the catalogues shared with the server.
COPY shared/locales/ /shared/locales/
RUN npm run build

# Same exact Rust as deploy/docker/dev.Dockerfile: bump them together.
FROM rust:1.100.0-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
COPY --from=web /clients/web/dist clients/web/dist
# Left out by default: moli-os/turso, the engine of `hot_backend = "turso"`.
ARG MOLI_FEATURES=
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p moli-os -p moli-master -p moli-module-host \
        --features "$MOLI_FEATURES" && \
    cp target/release/moli-os /moli-os && \
    cp target/release/moli-master /moli-master && \
    cp target/release/moli-module-host /moli-module-host

FROM scratch
COPY --from=build /moli-os /moli-os
COPY --from=build /moli-master /moli-master
COPY --from=build /moli-module-host /moli-module-host
ENV MOLI_CONFIG=/data/moli.toml
WORKDIR /data
USER 1000:1000
EXPOSE 8790
ENTRYPOINT ["/moli-os"]
CMD ["serve"]
