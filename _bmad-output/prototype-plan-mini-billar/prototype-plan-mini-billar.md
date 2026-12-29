---
title: "Mini Billar: plan de prototipo"
template: prototype-plan
version: 1.3.0
status: draft
created: "2026-12-29"
updated: "2026-12-29"
---

# Mini Billar: plan de prototipo

## Objetivo

Un juego que mezcla billar y minigolf, hecho en Rust con motor de físicas y motor 3D propios. Se meten las bolas numeradas en orden, con la menor cantidad de tiros, en mesas con peligros que cambian cómo se mueve la bola.

**La pregunta que responde el prototipo:** ¿es divertido tirar cuando la superficie cambia, o los peligros se sienten injustos?

**Qué haría descartar la idea** [SUPUESTO: lo confirma Henry]: que después de jugar los tres niveles varias veces no den ganas de repetirlos, o que los tiros fallados parezcan culpa del juego y no del jugador.

## Decisiones de Henry

- Cada nivel se gana con pocos tiros; tiene un par, como en minigolf.
- Físicas reales de billar, con peligros exagerados.
- Las mesas empiezan normales y se van complicando.
- La primera versión lleva arena, aceite, agua y viento.
- El motor de físicas y el motor 3D son propios.

## Reglas [SUPUESTO: ajustables al probar]

- Solo cuenta la bola con el número más bajo que quede en la mesa.
- Una bola metida fuera de orden vuelve a su lugar y suma 1 tiro.
- Si entra la blanca, vuelve a su lugar y suma 1 tiro.
- El nivel termina al meter la última bola.

## Plataforma y tecnología

- Rust, en un workspace con `physics` (sin gráficos), `game` (reglas y niveles) y `web`.
- Se prueba en el navegador con WebAssembly, también desde el teléfono. La versión de escritorio usa el mismo código.
- `glam` para matemáticas. Para el motor 3D, `wgpu` y `winit`; se comprobó que `wgpu` 31 compila para web con WebGL.
- Sin Bevy, Rapier ni otro motor.

## Físicas

- Paso fijo de 240 Hz; dentro de cada paso se calcula el instante de cada choque.
- Cada bola guarda velocidad y giro en tres ejes. Desliza hasta que el giro alcanza a la velocidad y después rueda.
- Cada superficie es un juego de parámetros: fricción al deslizar, resistencia al rodar, arrastre y empuje.
- El empuje del viento y del agua no mueve una bola quieta.

## Construcción

Esto es un prototipo. La vista es 2D desde arriba y se va a tirar: sirve para ajustar las físicas antes de hacer el motor 3D. Faltan a propósito rampas, multijugador, menús y arte final. Revisión: `quick`.

## Validación

- Pruebas automáticas de físicas: choques, rodado, que ninguna bola se salga y que el mismo tiro dé siempre el mismo resultado.
- Un buscador de tiros confirma que cada nivel se puede terminar.
- Henry juega los tres niveles y dice qué se siente mal.

## Después del prototipo

1. Ajustar físicas y peligros con lo que diga Henry.
2. Arquitectura y épicas con BMAD.
3. Motor 3D: mesa, bolas, cámara, luz y sombras.
4. Rampas y desniveles, que necesitan físicas con altura.
5. Más niveles y versión de escritorio.
