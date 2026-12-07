#!/bin/sh
# Run from the repository root. The artifacts are committed.
set -e
cargo build --manifest-path crates/rust-wire-client/Cargo.toml --target wasm32-unknown-unknown --release
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir crates/rust-wire/assets --out-name rust_wire_client \
  crates/rust-wire-client/target/wasm32-unknown-unknown/release/rust_wire_client.wasm
