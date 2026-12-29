# Mini Billar

Billar con peligros de minigolf, en Rust y con motor de físicas propio.

- `crates/physics`: motor de físicas, sin gráficos
- `crates/game`: reglas, peligros y niveles
- `crates/web` y `web/`: vista 2D provisional para el navegador
- `_bmad-output/`: plan del prototipo

```sh
cargo test                                   # pruebas
cargo run --release -p game --example solve  # ¿se puede ganar cada nivel?
cargo run --release -p game --example feel   # cuánto tarda la mesa en detenerse
./build-web.sh                               # compila a dist/ (abre dist/index.html)
```

Para compilar la web: `rustup target add wasm32-unknown-unknown` y `cargo install wasm-bindgen-cli --version 0.2.131`.
