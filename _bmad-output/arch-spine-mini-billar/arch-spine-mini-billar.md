---
title: "Mini Billar: arquitectura"
template: arch-spine
version: 1.0.0
status: draft
created: "2026-12-29"
updated: "2026-12-29"
sources: [../prototype-plan-mini-billar/prototype-plan-mini-billar.md]
---

# Mini Billar: arquitectura

Lo que no debe romperse al agregar niveles, peligros o gráficos.

## Diseño y límites

Capas en una sola dirección. Cada una solo conoce a las que están a su derecha.

```mermaid
flowchart LR
  web --> view --> game --> physics
  view --> render
```

| Crate | Se encarga de | No sabe de |
|---|---|---|
| `physics` | Movimiento, choques, superficies y postes móviles | Reglas, niveles, gráficos |
| `game` | Reglas, puntos, niveles y fuerza de los peligros | Gráficos, navegador |
| `render` | Mallas, luz, sombras y materiales con `wgpu` | Billar |
| `view` | Traducir el juego a un cuadro 3D y manejar la cámara | Navegador |
| `web` | Conectar con el navegador | Reglas |

## Decisiones

### AD-1: La física manda y el dibujo solo mira
- **Aplica a:** `view`, `render`, `web`
- **Evita:** que un cambio visual altere un tiro.
- **Regla:** ninguna capa de dibujo modifica `World`. Las animaciones propias, como la bola que cae, viven en `Scene`.

### AD-2: Paso fijo de 240 Hz
- **Aplica a:** todo
- **Evita:** que el mismo tiro cambie según la velocidad del teléfono.
- **Regla:** la física solo avanza en pasos `DT`. No usa reloj ni azar.

### AD-3: Un peligro es una superficie con parámetros
- **Aplica a:** `physics`, `game`
- **Evita:** código especial por cada peligro.
- **Regla:** cada peligro se define en `Kind::surface` con tres fuerzas. Solo se toca `physics` si hace falta un parámetro nuevo.

### AD-4: Un peligro hace una sola cosa
- **Aplica a:** niveles
- **Evita:** tiros que se sienten injustos.
- **Regla:** arena frena, hielo acelera, aceite curva, agua arrastra, viento empuja por ráfagas.

### AD-5: Lo que se ve es lo que choca
- **Aplica a:** `view`
- **Evita:** obstáculos que parecen sólidos y no lo son.
- **Regla:** todo objeto a la altura de la bola tiene choque. Lo que no choca va por encima, como los brazos del molino.

### AD-6: Todo corre en WebGL 2
- **Aplica a:** `render`
- **Evita:** que el juego deje de abrir en teléfonos.
- **Regla:** solo límites `downlevel_webgl2_defaults`, sin compute shaders. Si no hay WebGL, queda la vista 2D.

### AD-7: El taco sigue al dedo con cualquier cámara
- **Aplica a:** `view`, `web`
- **Evita:** que apuntar cambie al girar o acercar la vista.
- **Regla:** todo arrastre pasa por `Camera::drag`. Un dedo tira y dos mueven la cámara; un gesto de cámara nunca termina en tiro.

### AD-8: El desnivel es una altura sobre el plano
- **Aplica a:** `physics`, `view`
- **Evita:** que lo que se dibuja y lo que se calcula no coincidan.
- **Regla:** `Table::ground` da altura y pendiente, y es la única fuente para la física y la malla. Se dibuja exagerado con `physics::TALL` y todo lo que se apoya en el paño usa la misma exageración. Los choques se resuelven en el plano; vale mientras la pendiente sea menor a 0.35.

### AD-9: La guía de tiro es una simulación
- **Aplica a:** `physics`, `game`, `view`
- **Evita:** una guía que mienta cuando se agregue un peligro.
- **Regla:** `World::preview` copia la mesa y corre los mismos pasos que el tiro. No hay fórmulas aparte.

### AD-10: Una bola está apoyada o en el aire
- **Aplica a:** `physics`
- **Evita:** que las lomas lancen bolas sin querer y cambien niveles ya ajustados.
- **Regla:** solo despega donde el suelo se corta. En el aire no hay fricción ni superficie. Los choques de una bola en el aire usan la altura dibujada (`TALL`), y cada obstáculo tiene su altura en `WALL_TOP`, `POST_TOP` y `MOVER_TOP`. La banda del borde usa una altura muy grande, nunca infinita: al interpolar daría un valor inválido.

### AD-11: El progreso se guarda por `id` de nivel
- **Aplica a:** `game`, `web`
- **Evita:** perder o mezclar récords al reordenar o renombrar niveles.
- **Regla:** `Level::id` no cambia nunca. Las estrellas salen de `game::stars`. Si un nivel cambia tanto que su récord ya no es justo, se le pone un `id` nuevo.

### AD-12: Todo tiro termina y nadie queda atrapado
- **Aplica a:** `physics`, `game`
- **Evita:** niveles congelados o imposibles de terminar.
- **Regla:** los acercamientos menores a `NUDGE` no son choques, y un paso resuelve como máximo `MAX_HITS`. Las corrientes no forman circuitos cerrados. Desde cualquier punto de la mesa se llega a cualquier otro sin saltar; lo revisa la prueba `nadie_queda_atrapado`.

## Convenciones

| Tema | Convención |
|---|---|
| Unidades | Metros, segundos y radianes |
| Ejes en física | x a la derecha, y hacia el jugador, z hacia arriba |
| Ejes en pantalla | `(x, y, z)` de física pasa a `(x, z, y)`; el giro cambia de signo |
| Precisión | `f64` en física y juego, `f32` en gráficos |
| Colores | Lineales dentro de `render`; `rgb(0x...)` convierte |

## Versiones

| Nombre | Versión |
|---|---|
| Rust | 1.100, edición 2024 |
| `wgpu` | 31.0.1 |
| `glam` | 0.34 |
| `wasm-bindgen` | 0.2.131 |

## Revisión antes de publicar

- `cargo test --release` pasa.
- `cargo run --release -p game --example solve` gana todos los niveles.
- `cargo run --release -p game --example stuck` no encuentra tiros sin fin.
- `./build-web.sh` compila y se revisa una captura de cada nivel que cambió.

## Para después

| Decisión | Cuándo |
|---|---|
| Ventana de escritorio con `winit` | Al empezar la versión de escritorio; hoy los números de las bolas los dibuja el navegador y ahí harán falta incluidos |
| Niveles en archivos en vez de código | Cuando haya un editor; con 20 niveles el código sigue siendo corto y claro |
