FROM rust:1.100.0-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY backend ./backend
COPY agent ./agent
RUN --mount=type=cache,id=appmon-backend-phase9-cargo,target=/usr/local/cargo/registry --mount=type=cache,id=appmon-backend-phase9-target,target=/build/target RUSTUP_TOOLCHAIN="1.100.0-$(uname -m)-unknown-linux-gnu" cargo build --locked --release -p app-mon-backend && cp /build/target/release/app-mon-backend /usr/local/bin/app-mon-backend
FROM appmon-production:20261215
USER 0:0
RUN apt-get update && apt-get install -y --no-install-recommends python3 && rm -rf /var/lib/apt/lists/*
COPY --from=build /usr/local/bin/app-mon-backend /usr/local/bin/app-mon-backend
COPY deploy/production/netwatch_ui_restore.py deploy/production/history_integrity.py deploy/production/import-schema.json deploy/production/legacy-latest-index.sql /usr/local/lib/appmon/
USER 65532:65532
