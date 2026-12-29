#!/bin/sh
# Compila el juego para la web en dist/. Requiere wasm-bindgen-cli 0.2.131.
set -e
cd "$(dirname "$0")"
cargo build --release -p web --target wasm32-unknown-unknown
wasm-bindgen --target no-modules --no-typescript --remove-name-section --remove-producers-section --out-dir target/web target/wasm32-unknown-unknown/release/web.wasm
mkdir -p dist
cp web/index.html dist/
{ cat target/web/web.js; printf '\nconst MINI_BILLAR_WASM="%s";\n' "$(base64 < target/web/web_bg.wasm | tr -d '\n')"; } > dist/mini_billar.js
ls -l dist
