#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --quiet --package browser --profile browser --target wasm32-unknown-unknown
wasm-bindgen target/wasm32-unknown-unknown/browser/browser.wasm \
  --target web --remove-name-section --remove-producers-section --out-dir web/src/rules/built
