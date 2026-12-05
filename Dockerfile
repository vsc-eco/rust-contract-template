# Build image for Magi Rust contracts.
#
# binaryen provides wasm-opt, which is MANDATORY: raw wasm-ld output is
# refused by the node's consensus admission guard. See the readme.
FROM rust:1-slim-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends binaryen \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add wasm32-unknown-unknown

WORKDIR /work
