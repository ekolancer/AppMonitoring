FROM rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94 AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY backend ./backend
COPY agent ./agent
# Archives can predate the shared Cargo cache. Rebuild the local crate and
# embedded SQL migrations whenever Docker invalidates the source layer.
RUN --mount=type=cache,id=appmon-backend-phase9-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=appmon-backend-phase9-target,target=/build/target \
    touch backend/build.rs backend/src/lib.rs backend/src/main.rs && \
    RUSTUP_TOOLCHAIN="1.100.0-$(uname -m)-unknown-linux-gnu" cargo build --locked --release -p app-mon-backend && \
    cp /build/target/release/app-mon-backend /usr/local/bin/app-mon-backend
FROM postgres:16-trixie@sha256:8c56a5f8982cf54400049fdfa1887ac6c3894f9a3c2e1c96646a69a7b9751084 AS pgtools
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates age yara libpq5 liblz4-1 libzstd1 zlib1g \
    && rm -rf /var/lib/apt/lists/*
COPY --from=pgtools /usr/lib/postgresql/16/bin/pg_dump /usr/lib/postgresql/16/bin/pg_restore /usr/lib/postgresql/16/bin/
ENV PATH="/usr/lib/postgresql/16/bin:${PATH}"
COPY --from=build /usr/local/bin/app-mon-backend /usr/local/bin/app-mon-backend
RUN pg_dump --version && pg_restore --version && ! command -v python3 && ! command -v python
RUN mkdir -p /var/lib/appmon/backups && chown 65532:65532 /var/lib/appmon/backups
ENV BACKUP_DIR=/var/lib/appmon/backups
USER 65532:65532
EXPOSE 8000 9000
ENTRYPOINT ["app-mon-backend"]
