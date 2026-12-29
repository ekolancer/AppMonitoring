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
RUN --mount=type=cache,id=appmon-phase9-cargo,target=/usr/local/cargo/registry --mount=type=cache,id=appmon-phase9-target,target=/build/target \
    touch agent/src/lib.rs agent/src/main.rs && cargo build --locked --release -p appmon-agent --bin appmon-agent && cp /build/target/release/appmon-agent /usr/local/bin/appmon-agent
FROM cgr.dev/chainguard/wolfi-base@sha256:0832f44406b8c9adac5783a829e2cae1daa7a7f32f56e61135f13151995385fc
RUN apk add --no-cache ca-certificates libgcc
COPY --from=build /usr/local/bin/appmon-agent /usr/local/bin/appmon-agent
USER 65532:65532
ENTRYPOINT ["appmon-agent"]
