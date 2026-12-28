FROM rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94 AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY backend ./backend
COPY agent ./agent
RUN --mount=type=cache,id=appmon-phase9-cargo,target=/usr/local/cargo/registry --mount=type=cache,id=appmon-phase9-target,target=/build/target RUSTUP_TOOLCHAIN="1.100.0-$(uname -m)-unknown-linux-gnu" cargo build --locked --release -p appmon-agent && cp /build/target/release/appmon-agent /usr/local/bin/appmon-agent
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /usr/local/bin/appmon-agent /usr/local/bin/appmon-agent
USER 65532:65532
ENTRYPOINT ["appmon-agent"]
