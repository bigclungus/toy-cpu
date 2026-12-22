#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

rm -rf build/web build/deploy
tsc
cargo build --locked --manifest-path web/Cargo.toml --target wasm32-unknown-unknown --release
cp web/target/wasm32-unknown-unknown/release/toy_cpu_web.wasm build/web/

# Stage only runtime files. Tests import these same compiled modules.
mkdir -p dist
cp deploy/start build/deploy/server.mjs web/{index.html,style.css} \
  build/web/{app.js,assembler.js,program-storage.js,cpu.js,toy_cpu_web.wasm} dist/
