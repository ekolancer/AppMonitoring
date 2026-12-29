FROM cgr.dev/chainguard/wolfi-base@sha256:0832f44406b8c9adac5783a829e2cae1daa7a7f32f56e61135f13151995385fc AS build
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo
ENV PATH="/usr/local/cargo/bin:${PATH}"
RUN apk add --no-cache ca-certificates build-base rustup perl pkgconf
RUN rustup toolchain install 1.100.0 --profile minimal --no-self-update
ENV PATH="/opt/rust/bin:${PATH}"
RUN ln -s "$(rustup run 1.100.0 rustc --print sysroot)" /opt/rust && rustc --version && cargo --version
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY backend ./backend
COPY agent ./agent
# Archives can predate the shared Cargo cache. Rebuild the local crate and
# embedded SQL migrations whenever Docker invalidates the source layer.
RUN --mount=type=cache,id=appmon-backend-phase9-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=appmon-backend-phase9-target,target=/build/target \
    touch backend/build.rs backend/src/lib.rs backend/src/main.rs && \
    cargo build --locked --release -p app-mon-backend && \
    cp /build/target/release/app-mon-backend /usr/local/bin/app-mon-backend
# Linux AMD64 deployment. Extract only the exact client and compiler packages.
FROM cgr.dev/chainguard/wolfi-base@sha256:0832f44406b8c9adac5783a829e2cae1daa7a7f32f56e61135f13151995385fc AS unpack
RUN apk add --no-cache dpkg

FROM unpack AS pgtools
ADD --checksum=sha256:67f09aad40784836121a9d5ddf21d3153bd62104b209176db01924015b2510b9 https://apt.postgresql.org/pub/repos/apt/pool/main/p/postgresql-16/postgresql-client-16_16.16-1.pgdg13%2B1_amd64.deb /pg.deb
RUN dpkg-deb -x /pg.deb /out && dpkg-deb -f /pg.deb > /pg.control

FROM unpack AS runtime_tools
ADD --checksum=sha256:b93ae6e06672919c28eb018e7e13af34f1a94fc357f21e28488d339faf53ec98 https://deb.debian.org/debian/pool/main/p/postgresql-17/libpq5_17.12-0+deb13u1_amd64.deb /libpq5.deb
ADD --checksum=sha256:71e9b19fb664a987b00cab6278f87d8d1462ff2aee929f165ae5286e16a63bfd https://deb.debian.org/debian/pool/main/y/yara/yara_4.6.0-1_amd64.deb /yara.deb
ADD --checksum=sha256:91c836336b6115e381354e0d5f8ab984453d4705887e158ea7f65e8a48fbd720 https://deb.debian.org/debian/pool/main/y/yara/libyara10_4.6.0-1_amd64.deb /libyara10.deb
RUN set -e; for pkg in libpq5 yara libyara10; do \
        dpkg-deb -x "/$pkg.deb" /out; dpkg-deb -f "/$pkg.deb" > "/$pkg.control"; \
    done; \
    cp -L /out/usr/lib/x86_64-linux-gnu/libpq.so.5 /tmp/libpq.so.5; \
    cp -L /out/usr/lib/x86_64-linux-gnu/libyara.so.10 /tmp/libyara.so.10

FROM cgr.dev/chainguard/wolfi-base@sha256:0832f44406b8c9adac5783a829e2cae1daa7a7f32f56e61135f13151995385fc
RUN apk add --no-cache ca-certificates libgcc bash age liblz4-1 libzstd1 zlib libmagic jansson \
    so:libldap.so.2 so:libgssapi_krb5.so.2 so:libssl.so.3
COPY --from=runtime_tools /tmp/libyara.so.10 /tmp/libpq.so.5 /usr/lib/
COPY --from=runtime_tools /out/usr/bin/yara /out/usr/bin/yarac /usr/bin/
COPY --from=pgtools /out/usr/lib/postgresql/16/bin/pg_dump /out/usr/lib/postgresql/16/bin/pg_restore /usr/lib/postgresql/16/bin/
# Keep package provenance available for the supplementary Debian advisory check.
COPY --from=runtime_tools /*.control /usr/share/appmon/packages/
COPY --from=pgtools /pg.control /usr/share/appmon/packages/
ENV PATH="/usr/lib/postgresql/16/bin:${PATH}"
COPY --from=build /usr/local/bin/app-mon-backend /usr/local/bin/app-mon-backend
RUN pg_dump --version && pg_restore --version && ! command -v python3 && ! command -v python
RUN mkdir -p /var/lib/appmon/backups && chown 65532:65532 /var/lib/appmon/backups
ENV BACKUP_DIR=/var/lib/appmon/backups
USER 65532:65532
EXPOSE 8000 9000
ENTRYPOINT ["app-mon-backend"]
