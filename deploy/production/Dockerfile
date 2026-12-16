FROM rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94 AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY backend ./backend
COPY agent ./agent
RUN --mount=type=cache,id=appmon-backend-phase9-cargo,target=/usr/local/cargo/registry --mount=type=cache,id=appmon-backend-phase9-target,target=/build/target RUSTUP_TOOLCHAIN="1.100.0-$(uname -m)-unknown-linux-gnu" cargo build --locked --release -p app-mon-backend && cp /build/target/release/app-mon-backend /usr/local/bin/app-mon-backend
# Verified immutable runtime base: PostgreSQL16 tools + YARA, no Python.
FROM appmon-production:20261215
USER 0:0
COPY --from=build /usr/local/bin/app-mon-backend /usr/local/bin/app-mon-backend
RUN ! command -v python3 && ! command -v python
USER 65532:65532
