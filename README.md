# Mini Billar

Billar con peligros de minigolf, en Rust y con motor de físicas propio.

- `crates/physics`: motor de físicas, sin gráficos
- `crates/game`: reglas, peligros y niveles
- `crates/render`: motor 3D sobre `wgpu`, con sombras y materiales propios
- `crates/view`: convierte el juego en una escena 3D
- `crates/web` y `web/`: conexión con el navegador y vista 2D de respaldo
- `_bmad-output/`: plan del prototipo y arquitectura

```sh
cargo test                                   # pruebas
cargo run --release -p game --example solve  # ¿se puede ganar cada nivel?
cargo run --release -p game --example solve 14 20 5  # par: 5 personas simuladas, niveles 14 a 20
cargo run --release -p game --example stuck  # ¿algún tiro no termina?
cargo run --release -p game --example feel   # cuánto tarda la mesa en detenerse
./build-web.sh                               # compila a dist/ (abre dist/index.html)
```

Para compilar la web: `rustup target add wasm32-unknown-unknown` y `cargo install wasm-bindgen-cli --version 0.2.131`.
