FROM rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94 AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY backend ./backend
RUN cargo build --locked --release
FROM postgres:16-bookworm@sha256:cd0e9518bda5f2ea667ff84d22795d089720c883f288e215d97ce57437e8ef37
COPY --from=build /build/target/release/app-mon-backend /usr/local/bin/app-mon-backend
RUN mkdir -p /var/lib/appmon/backups && chown 65532:65532 /var/lib/appmon/backups
ENV BACKUP_DIR=/var/lib/appmon/backups
USER 65532:65532
EXPOSE 8000 9000
ENTRYPOINT ["app-mon-backend"]
