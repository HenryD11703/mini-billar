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

**Qué haría descartar la idea** [SUPUESTO: lo confirma Henry]: que después de jugar los niveles varias veces no den ganas de repetirlos, o que los tiros fallados parezcan culpa del juego y no del jugador.

## Decisiones de Henry

- Cada nivel se gana con pocos tiros; tiene un par, como en minigolf.
- Físicas reales de billar, con peligros exagerados.
- Las mesas empiezan normales y se van complicando.
- La primera versión lleva arena, aceite, agua y viento. Después se agregó hielo.
- El hielo acelera y el aceite desvía.
- El jugador puede mover la cámara.
- La línea de tiro enseña el inicio de la curva, no todo el recorrido.
- El motor de físicas y el motor 3D son propios.

## Reglas [SUPUESTO: ajustables al probar]

- Solo cuenta la bola con el número más bajo que quede en la mesa.
- Una bola metida fuera de orden vuelve a su lugar y suma 1 tiro.
- Si la blanca entra o cae en un hueco, vuelve a donde estaba antes del tiro y suma 1, como en golf.
- Cualquier otra bola que cae en un hueco vuelve a su lugar inicial y suma 1 tiro.
- El nivel termina al meter la última bola.

## Menú y progreso

- El juego abre en un menú con una miniatura de cada mesa. Todos los niveles están abiertos desde el inicio.
- **Estrellas:** 3 bajo par, 2 en el par, 1 por terminar.
- Se guarda el mejor puntaje de cada nivel en el navegador y, dentro de Claude, también en la cuenta de quien juega. Al juntar dos dispositivos gana el puntaje menor.

## Plataforma y tecnología

- Rust, en un workspace por capas; ver `arch-spine-mini-billar.md`.
- Se prueba en el navegador con WebAssembly, también desde el teléfono. La versión de escritorio usa el mismo código.
- `glam` para matemáticas. Para el motor 3D, `wgpu` y `winit`; se comprobó que `wgpu` 31 compila para web con WebGL.
- Sin Bevy, Rapier ni otro motor.

## Físicas

- Paso fijo de 240 Hz; dentro de cada paso se calcula el instante de cada choque.
- Cada bola guarda velocidad y giro en tres ejes. Desliza hasta que el giro alcanza a la velocidad y después rueda.
- Cada superficie es un juego de parámetros: fricción al deslizar, resistencia al rodar, arrastre y empuje.
- Una bola quieta sigue quieta hasta que algo la golpee.

## Peligros

Cada peligro hace una sola cosa, para que el jugador pueda anticiparla. Todos tienen tres fuerzas y se ajustan en `crates/game/src/levels.rs`.

| Peligro | Qué hace | Suave | Medio | Fuerte |
|---|---|---|---|---|
| Arena | Frena | 3 veces el paño | 5 veces | 8 veces |
| Hielo | Acelera hacia donde va la bola; el efecto casi no agarra | 0.8 m/s² | 1.4 m/s² | 2.2 m/s² |
| Aceite | Curva la bola hacia el lado en que gira la mancha | 11° cada 10 cm | 18° | 29° |
| Agua | Arrastra hacia donde corre | 0.5 m/s | 0.8 m/s | 1.2 m/s |
| Viento | Desvía | 1.0 m/s², constante | 1.6 m/s², ráfaga cada 3.2 s | 2.4 m/s², ráfaga cada 2.4 s |
| Poste móvil | Golpea y cierra el paso | Va y viene | Gira en molino | |

- El hielo le da a cada bola 1.6 m/s como máximo por tiro, para que no rebote sin fin.
- Los postes y las ráfagas siguen moviéndose mientras se apunta: elegir el momento es parte del tiro.

## Desniveles

- **Loma:** desvía hacia afuera. Un tiro débil regresa; uno fuerte la pasa.
- **Hoyo:** desvía hacia el centro y atrapa la bola si va despacio.
- **Meseta:** zona alta y plana con rampas en los cuatro lados.
- En lomas, hoyos y mesetas la bola siempre va pegada al paño, aunque vaya rápido.
- Todo desnivel llega a cero antes de paredes y troneras.
- En pantalla, lo alto es dorado y lo hondo azul oscuro. Las líneas corren cuesta abajo: salen de las lomas y entran en los hoyos.

## Saltos

- **Rampa:** la bola despega al llegar al corte; entre más rápido, más lejos. De lado o por atrás choca como una pared.
- **Hueco:** sin fondo. Se pasa volando.
- **Cerca, postes y otras bolas:** se pueden pasar por encima si la bola va lo bastante alta. La banda del borde no.
- En el aire solo empuja el viento, y una bola alta pasa sobre las troneras.
- La línea de tiro muestra el vuelo en amarillo. Si termina en un hueco, lo marca en rojo.

## Línea de tiro

- Usa la fuerza y el efecto elegidos, y llega hasta el primer choque.
- Si el tiro se curva, termina 35 cm después de empezar a desviarse. Se ajusta con `GUIDE_CURVE`: más es más fácil.

## Niveles

1. Paño limpio: aprender a tirar.
2. La trampa: arena.
3. La pista: hielo.
4. El derrame: aceite.
5. El río: agua que lleva a la tronera.
6. Ventarrón: ráfagas y un poste que va y viene.
7. La loma.
8. Los hoyos.
9. La meseta.
10. El salto: saltar el hueco o cruzar un puente angosto.
11. La cerca: saltarla o rodearla por la arena.
12. El barranco: saltar por el centro o rodearlo por aceite o hielo.
13. El molino: todos los peligros juntos, sin desniveles.
14. El embudo: un hoyo enorme al centro.
15. Las dunas: lomas y arena.
16. El despegue: hielo antes de la rampa y viento durante el vuelo.
17. El foso: una corriente en U alrededor de una meseta.
18. Las compuertas: paredes con postes que abren y cierran el paso.
19. Doble salto: dos huecos con puentes en lados opuestos.
20. La gran final: cinco bolas y casi todos los peligros.

**Par:** sale de partidas simuladas con puntería humana (0.6° y 5% de fuerza de error). Se pone un poco por debajo de la mediana. No se baja el par de un nivel ya publicado, para no quitar estrellas.

## Construcción

Esto es un prototipo. Las físicas se ajustaron con una vista 2D; ahora la principal es 3D y la 2D queda de respaldo. Faltan a propósito multijugador y arte final. Revisión: `quick`.

## Validación

- Pruebas automáticas de físicas: choques, rodado, que ninguna bola se salga y que el mismo tiro dé siempre el mismo resultado.
- Un buscador de tiros confirma que cada nivel se puede terminar.
- Henry juega los veinte niveles y dice qué se siente mal.

**Primera prueba (29 de diciembre):** la fuerza estaba bien. El agua casi no se notaba, faltaba definir qué hace cada peligro, los obstáculos eran muy sencillos y la blanca seguía como en hielo. Se subió la resistencia del paño de 0.012 a 0.04: con 70% de fuerza, la blanca pasó de rodar 1.60 m a 0.94 m después de chocar.

**Segunda prueba (29 de diciembre):** la blanca ya se siente bien y todos los niveles fueron divertidos. El aceite pasó a desviar y su aceleración se movió a un peligro nuevo, el hielo.

**Tercera prueba (29 de diciembre):** el 3D va fluido en el teléfono de Henry y se apunta bien. Pidió poder mover la cámara y manchas de aceite más pequeñas y menos feas. Las manchas se redujeron y curvan más por centímetro, para que sigan pesando en el tiro.

**Cuarta prueba (29 de diciembre):** las pendientes empujan lo justo, pero casi no se veían. Se les puso color y líneas en movimiento, y se dibujan 1.9 veces más altas sin cambiar la física. También pidió que la línea de tiro mostrara la curva.

**Quinta prueba (30 de diciembre):** todo bien con los saltos.

## Después del prototipo

1. Ajustar los niveles nuevos con lo que diga Henry.
2. Dos jugadores por turnos.
3. Versión de escritorio.
