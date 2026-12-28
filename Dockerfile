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
FROM postgres:16-bookworm@sha256:cd0e9518bda5f2ea667ff84d22795d089720c883f288e215d97ce57437e8ef37
COPY --from=build /usr/local/bin/app-mon-backend /usr/local/bin/app-mon-backend
RUN apt-get update && apt-get install -y --no-install-recommends yara age && rm -rf /var/lib/apt/lists/* \
    && ! command -v python3 && ! command -v python
RUN mkdir -p /var/lib/appmon/backups && chown 65532:65532 /var/lib/appmon/backups
ENV BACKUP_DIR=/var/lib/appmon/backups
USER 65532:65532
EXPOSE 8000 9000
ENTRYPOINT ["app-mon-backend"]
