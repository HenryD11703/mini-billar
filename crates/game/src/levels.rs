use glam::{DVec2, dvec2};
use physics::{CLOTH, Circle, Mover, Path, Relief, Shape, Surface, Table, WALL_TOP, Wall, Zone};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Frena.
    Sand,
    /// Acelera.
    Ice,
    /// Curva el rumbo hacia un lado.
    Oil,
    /// Arrastra hacia donde corre.
    Water,
    /// Desvía, por ráfagas.
    Wind,
}

impl Kind {
    /// Aquí se ajusta la dificultad: `force` va de 1 (suave) a 3 (fuerte).
    pub fn surface(self, force: usize, dir: DVec2) -> Surface {
        let by = |v: [f64; 3]| v[force.clamp(1, 3) - 1];
        match self {
            Kind::Sand => Surface { slide: 0.5, roll: by([0.12, 0.2, 0.32]), ..CLOTH },
            Kind::Ice => Surface { slide: 0.012, roll: 0.006, boost: by([0.8, 1.4, 2.2]), ..CLOTH },
            // El lado lo da el signo de `dir.x`: positivo curva a la derecha de la bola.
            Kind::Oil => Surface { slide: 0.03, curl: by([1.9, 3.2, 5.0]) * dir.x, ..CLOTH },
            Kind::Water => Surface {
                slide: 0.12,
                drag: by([1.8, 2.4, 3.0]),
                flow: dir * by([0.5, 0.8, 1.2]),
                ..CLOTH
            },
            Kind::Wind => Surface {
                push: dir * by([1.0, 1.6, 2.4]),
                gust: by([0.0, 3.2, 2.4]),
                ..CLOTH
            },
        }
    }
}

/// (tipo, fuerza, forma, dirección)
type Hazard = (Kind, usize, Shape, DVec2);

pub struct Built {
    pub table: Table,
    /// Tipo y fuerza de cada zona, en el orden de `table.zones`.
    pub kinds: Vec<(Kind, usize)>,
    pub spots: Vec<DVec2>,
}

pub struct Level {
    /// Con esto se guardan los récords: no cambia aunque el nivel cambie de lugar o nombre.
    pub id: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub par: u32,
    pub build: fn() -> Built,
}

pub const LEVELS: [Level; 20] = [
    Level { id: "clean", name: "Paño limpio", hint: "Un dedo jala el taco, dos mueven la cámara", par: 5, build: clean },
    Level { id: "sand", name: "La trampa", hint: "La arena frena la bola: pégale más fuerte", par: 5, build: sand },
    Level { id: "ice", name: "La pista", hint: "El hielo acelera la bola: pégale suave", par: 7, build: ice },
    Level { id: "oil", name: "El derrame", hint: "El aceite curva la bola hacia donde gira", par: 6, build: oil },
    Level { id: "river", name: "El río", hint: "El agua arrastra la bola hacia la tronera", par: 5, build: river },
    Level { id: "gale", name: "Ventarrón", hint: "Viento por ráfagas: espera la calma", par: 7, build: gale },
    Level { id: "hill", name: "La loma", hint: "La loma desvía: pásala con fuerza o rodéala", par: 7, build: hill },
    Level { id: "hollows", name: "Los hoyos", hint: "Los hoyos atrapan la bola si va despacio", par: 6, build: hollows },
    Level { id: "mesa", name: "La meseta", hint: "Sube la rampa sin pasarte del otro lado", par: 6, build: mesa },
    Level { id: "leap", name: "El salto", hint: "Salta con fuerza o cruza el puente angosto", par: 9, build: leap },
    Level { id: "fence", name: "La cerca", hint: "Sáltala o busca el paso de la derecha", par: 6, build: fence },
    Level { id: "gorge", name: "El barranco", hint: "Salta por el centro o rodéalo con cuidado", par: 7, build: gorge },
    Level { id: "mill", name: "El molino", hint: "Solo chocan las puntas del molino", par: 7, build: mill },
    Level { id: "funnel", name: "El embudo", hint: "Todo rueda al centro: rodéalo o crúzalo", par: 8, build: funnel },
    Level { id: "dunes", name: "Las dunas", hint: "Lomas y arena: mide bien la fuerza", par: 7, build: dunes },
    Level { id: "takeoff", name: "El despegue", hint: "El hielo impulsa y el viento desvía el vuelo", par: 9, build: takeoff },
    Level { id: "moat", name: "El foso", hint: "La corriente rodea la meseta: aprovéchala", par: 7, build: moat },
    Level { id: "gates", name: "Las compuertas", hint: "Espera a que se abra el paso", par: 6, build: gates },
    Level { id: "double", name: "Doble salto", hint: "Salta los huecos o usa los puentes", par: 7, build: double },
    Level { id: "final", name: "La gran final", hint: "Cinco bolas y de todo un poco. ¡Suerte!", par: 9, build: finale },
];

const W: f64 = 1.0;
const H: f64 = 1.8;

/// Mesa rectangular con seis troneras.
fn table() -> Table {
    let (c, s) = (0.085, 0.065);
    let m = H / 2.0;
    let mut walls = vec![wall(c, 0.0, W - c, 0.0), wall(c, H, W - c, H)];
    for x in [0.0, W] {
        walls.push(wall(x, c, x, m - s));
        walls.push(wall(x, m + s, x, H - c));
    }
    // La banda del borde no se puede saltar.
    walls.iter_mut().for_each(|w| w.top = [9.0; 2]);
    let mut pockets = vec![];
    for (x, out) in [(0.0, -0.03), (W, W + 0.03)] {
        for y in [0.0, H] {
            pockets.push(Circle { c: dvec2(x, y), r: 0.07 });
        }
        pockets.push(Circle { c: dvec2(out, m), r: 0.052 });
    }
    Table { size: dvec2(W, H), walls, pockets, ..Default::default() }
}

/// Pared interior: una bola en el aire puede pasarla.
fn wall(ax: f64, ay: f64, bx: f64, by: f64) -> Wall {
    Wall { a: dvec2(ax, ay), b: dvec2(bx, by), top: [WALL_TOP; 2], face: false }
}
fn post(x: f64, y: f64, r: f64) -> Circle {
    Circle { c: dvec2(x, y), r }
}
fn ellipse(x: f64, y: f64, rx: f64, ry: f64) -> Shape {
    Shape::Ellipse { center: dvec2(x, y), radii: dvec2(rx, ry) }
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
    Shape::Rect { min: dvec2(x0, y0), max: dvec2(x1, y1) }
}
/// Poste central con aspas que giran.
fn windmill(t: &mut Table, x: f64, y: f64, r: f64, blades: usize, speed: f64) {
    t.posts.push(post(x, y, 0.025));
    for k in 0..blades {
        let phase = TAU * k as f64 / blades as f64;
        t.movers.push(Mover { path: Path::Orbit { c: dvec2(x, y), r, speed, phase }, r: 0.025 });
    }
}
fn slider(ax: f64, ay: f64, bx: f64, by: f64, period: f64) -> Mover {
    Mover { path: Path::Slide { a: dvec2(ax, ay), b: dvec2(bx, by), period }, r: 0.035 }
}
fn finish(mut table: Table, zones: &[Hazard], spots: &[(f64, f64)]) -> Built {
    table.zones =
        zones.iter().map(|z| Zone { shape: z.2, surface: z.0.surface(z.1, z.3) }).collect();
    Built {
        table,
        kinds: zones.iter().map(|z| (z.0, z.1)).collect(),
        spots: spots.iter().map(|p| dvec2(p.0, p.1)).collect(),
    }
}

fn clean() -> Built {
    finish(table(), &[], &[(0.5, 1.4), (0.3, 0.75), (0.72, 0.42), (0.45, 0.28)])
}

fn sand() -> Built {
    let mut t = table();
    t.walls.push(wall(0.36, 1.08, 0.64, 1.08));
    let zones = [
        (Kind::Sand, 2, ellipse(0.27, 0.62, 0.21, 0.18), DVec2::ZERO),
        (Kind::Sand, 1, ellipse(0.8, 0.95, 0.16, 0.2), DVec2::ZERO),
        (Kind::Sand, 3, ellipse(0.72, 0.24, 0.15, 0.11), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.8, 0.62), (0.27, 0.6), (0.45, 0.22)])
}

fn oil() -> Built {
    let mut t = table();
    t.posts.push(post(0.5, 0.9, 0.035));
    t.walls.push(wall(0.4, 0.4, 0.6, 0.4));
    let zones = [
        (Kind::Oil, 1, ellipse(0.25, 0.98, 0.12, 0.12), DVec2::X),
        (Kind::Oil, 2, ellipse(0.75, 0.98, 0.12, 0.12), DVec2::NEG_X),
        (Kind::Oil, 3, ellipse(0.5, 0.6, 0.11, 0.1), DVec2::X),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.25, 0.62), (0.77, 0.6), (0.5, 0.2)])
}

fn ice() -> Built {
    let mut t = table();
    t.posts.extend([post(0.5, 0.62, 0.035), post(0.2, 0.95, 0.035), post(0.8, 0.95, 0.035)]);
    let zones = [
        (Kind::Ice, 2, rect(0.36, 0.78, 0.64, 1.28), DVec2::ZERO),
        (Kind::Ice, 1, ellipse(0.2, 0.36, 0.14, 0.2), DVec2::ZERO),
        (Kind::Ice, 3, ellipse(0.8, 0.36, 0.14, 0.2), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.2, 0.68), (0.8, 0.66), (0.5, 0.24)])
}

fn river() -> Built {
    let mut t = table();
    t.walls.extend([wall(0.0, 0.62, 0.2, 0.62), wall(0.8, 1.2, W, 1.2)]);
    t.posts.push(post(0.5, 0.52, 0.035));
    let zones = [
        (Kind::Water, 2, rect(0.0, 0.76, W, 1.04), DVec2::X),
        (Kind::Sand, 2, ellipse(0.8, 0.3, 0.14, 0.12), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.35, 1.2), (0.7, 0.62), (0.3, 0.3)])
}

fn gale() -> Built {
    let mut t = table();
    t.movers.push(slider(0.3, 0.92, 0.7, 0.92, 4.5));
    t.walls.extend([wall(0.0, 0.3, 0.16, 0.3), wall(0.84, 1.15, W, 1.15)]);
    let zones = [
        (Kind::Wind, 2, rect(0.0, 1.0, W, 1.3), DVec2::X),
        (Kind::Wind, 3, rect(0.0, 0.42, W, 0.76), DVec2::NEG_X),
    ];
    finish(t, &zones, &[(0.5, 1.55), (0.3, 0.8), (0.7, 0.58), (0.5, 0.2)])
}

fn bump(x: f64, y: f64, rx: f64, ry: f64, h: f64) -> Relief {
    Relief::Bump { c: dvec2(x, y), radii: dvec2(rx, ry), h }
}

fn hill() -> Built {
    let mut t = table();
    t.reliefs.extend([bump(0.5, 0.86, 0.36, 0.34, 0.036), bump(0.8, 0.36, 0.13, 0.13, 0.014)]);
    t.walls.push(wall(0.0, 1.3, 0.16, 1.3));
    finish(t, &[], &[(0.5, 1.5), (0.5, 0.3), (0.16, 0.6), (0.84, 0.62)])
}

fn hollows() -> Built {
    let mut t = table();
    t.reliefs.extend([
        bump(0.28, 0.52, 0.18, 0.18, -0.022),
        bump(0.72, 0.78, 0.18, 0.18, -0.026),
        bump(0.38, 1.08, 0.16, 0.16, -0.022),
    ]);
    t.posts.push(post(0.5, 0.36, 0.035));
    let zones = [(Kind::Sand, 1, ellipse(0.8, 0.26, 0.12, 0.1), DVec2::ZERO)];
    finish(t, &zones, &[(0.5, 1.5), (0.28, 0.52), (0.72, 0.78), (0.5, 0.2)])
}

fn mesa() -> Built {
    let mut t = table();
    let (min, max) = (dvec2(0.17, 0.38), dvec2(0.83, 1.04));
    t.reliefs.push(Relief::Mesa { min, max, ramp: 0.18, h: 0.034 });
    t.posts.push(post(0.5, 0.71, 0.03));
    let zones = [(Kind::Ice, 1, rect(0.4, 1.1, 0.6, 1.3), DVec2::ZERO)];
    finish(t, &zones, &[(0.5, 1.5), (0.42, 0.62), (0.88, 0.32), (0.3, 0.2)])
}

fn leap() -> Built {
    let mut t = table();
    t.pits.push([dvec2(0.0, 0.6), dvec2(0.83, 0.74)]);
    t.add_ramp(dvec2(0.5, 1.02), dvec2(0.5, 0.79), 0.17, 0.036);
    finish(t, &[], &[(0.5, 1.5), (0.16, 1.2), (0.25, 0.25), (0.75, 0.25)])
}

fn fence() -> Built {
    let mut t = table();
    t.walls.push(wall(0.0, 0.7, 0.77, 0.7));
    t.add_ramp(dvec2(0.35, 1.06), dvec2(0.35, 0.83), 0.12, 0.036);
    let zones = [(Kind::Sand, 3, ellipse(0.87, 0.72, 0.1, 0.1), DVec2::ZERO)];
    finish(t, &zones, &[(0.5, 1.5), (0.3, 0.3), (0.7, 0.45), (0.5, 0.2)])
}

fn gorge() -> Built {
    let mut t = table();
    t.pits.push([dvec2(0.3, 0.6), dvec2(0.7, 0.82)]);
    t.add_ramp(dvec2(0.5, 1.12), dvec2(0.5, 0.87), 0.12, 0.036);
    let zones = [
        (Kind::Oil, 1, ellipse(0.15, 0.66, 0.1, 0.1), DVec2::X),
        (Kind::Ice, 1, ellipse(0.85, 0.66, 0.1, 0.12), DVec2::ZERO),
        (Kind::Wind, 2, rect(0.0, 0.1, W, 0.4), DVec2::X),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.5, 0.32), (0.16, 0.42), (0.8, 0.25)])
}

fn mill() -> Built {
    let mut t = table();
    windmill(&mut t, 0.5, 0.66, 0.2, 3, 1.1);
    t.walls.extend([wall(0.0, 0.66, 0.14, 0.66), wall(0.86, 0.66, W, 0.66)]);
    let zones = [
        (Kind::Water, 3, rect(0.0, 1.02, W, 1.22), DVec2::NEG_X),
        (Kind::Oil, 2, ellipse(0.17, 0.3, 0.085, 0.085), DVec2::X),
        (Kind::Ice, 1, ellipse(0.84, 0.86, 0.12, 0.09), DVec2::ZERO),
        (Kind::Sand, 3, ellipse(0.5, 0.18, 0.13, 0.1), DVec2::ZERO),
        (Kind::Wind, 2, rect(0.7, 0.1, 0.98, 0.5), DVec2::Y),
    ];
    finish(t, &zones, &[(0.5, 1.55), (0.3, 0.93), (0.82, 0.32), (0.5, 0.17)])
}

fn funnel() -> Built {
    let mut t = table();
    t.reliefs.push(bump(0.5, 0.82, 0.34, 0.36, -0.036));
    t.posts.extend([post(0.32, 0.36, 0.035), post(0.68, 0.36, 0.035)]);
    let zones = [
        (Kind::Ice, 1, ellipse(0.5, 1.27, 0.14, 0.07), DVec2::ZERO),
        (Kind::Sand, 2, ellipse(0.12, 0.62, 0.09, 0.12), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.55), (0.12, 0.4), (0.87, 0.55), (0.5, 0.82), (0.5, 0.22)])
}

fn dunes() -> Built {
    let mut t = table();
    t.reliefs.extend([
        bump(0.28, 1.06, 0.2, 0.17, 0.024),
        bump(0.7, 0.8, 0.2, 0.17, 0.026),
        bump(0.3, 0.46, 0.19, 0.16, 0.022),
    ]);
    let zones = [
        (Kind::Sand, 2, ellipse(0.72, 1.12, 0.17, 0.1), DVec2::ZERO),
        (Kind::Sand, 1, ellipse(0.28, 0.76, 0.16, 0.09), DVec2::ZERO),
        (Kind::Sand, 3, ellipse(0.72, 0.42, 0.13, 0.09), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.28, 0.76), (0.88, 0.58), (0.72, 0.42), (0.45, 0.18)])
}

fn takeoff() -> Built {
    let mut t = table();
    t.pits.push([dvec2(0.2, 0.64), dvec2(0.8, 0.77)]);
    t.add_ramp(dvec2(0.5, 1.08), dvec2(0.5, 0.83), 0.2, 0.036);
    let zones = [
        (Kind::Ice, 1, rect(0.4, 1.14, 0.6, 1.36), DVec2::ZERO),
        (Kind::Wind, 1, rect(0.0, 0.44, W, 0.82), DVec2::X),
    ];
    finish(t, &zones, &[(0.5, 1.55), (0.15, 1.2), (0.3, 0.3), (0.78, 0.32), (0.5, 0.17)])
}

fn moat() -> Built {
    let mut t = table();
    let (min, max) = (dvec2(0.29, 0.6), dvec2(0.71, 1.1));
    t.reliefs.push(Relief::Mesa { min, max, ramp: 0.13, h: 0.026 });
    let zones = [
        // Forma de U: si se cerrara, una bola daría vueltas sin parar.
        (Kind::Water, 2, rect(0.72, 0.58, W, 1.2), DVec2::NEG_Y),
        (Kind::Water, 2, rect(0.28, 0.44, W, 0.58), DVec2::NEG_X),
        (Kind::Water, 2, rect(0.0, 0.44, 0.28, 1.12), DVec2::Y),
    ];
    finish(t, &zones, &[(0.5, 1.55), (0.5, 0.85), (0.2, 0.26), (0.8, 0.26), (0.5, 0.16)])
}

fn gates() -> Built {
    let mut t = table();
    t.walls.extend([wall(0.0, 1.2, 0.32, 1.2), wall(0.68, 1.2, W, 1.2), wall(0.25, 0.64, 0.75, 0.64)]);
    t.movers.extend([slider(0.38, 1.07, 0.62, 1.07, 3.2), slider(0.25, 0.51, 0.75, 0.51, 4.4)]);
    let zones = [(Kind::Oil, 1, ellipse(0.13, 0.64, 0.09, 0.09), DVec2::X)];
    finish(t, &zones, &[(0.5, 1.5), (0.5, 0.82), (0.14, 0.36), (0.86, 0.36), (0.5, 0.2)])
}

fn double() -> Built {
    let mut t = table();
    t.pits.extend([[dvec2(0.0, 1.13), dvec2(0.83, 1.22)], [dvec2(0.17, 0.45), dvec2(W, 0.54)]]);
    t.add_ramp(dvec2(0.35, 1.46), dvec2(0.35, 1.25), 0.24, 0.034);
    t.add_ramp(dvec2(0.65, 0.78), dvec2(0.65, 0.57), 0.24, 0.034);
    finish(t, &[], &[(0.5, 1.62), (0.2, 0.75), (0.25, 0.2), (0.78, 0.2)])
}

fn finale() -> Built {
    let mut t = table();
    windmill(&mut t, 0.5, 0.78, 0.17, 3, 1.3);
    t.reliefs.extend([bump(0.17, 0.52, 0.13, 0.13, -0.02), bump(0.83, 0.52, 0.13, 0.13, 0.018)]);
    t.pits.push([dvec2(0.4, 0.38), dvec2(0.6, 0.48)]);
    let zones = [
        (Kind::Water, 2, rect(0.0, 1.2, W, 1.34), DVec2::X),
        (Kind::Oil, 1, ellipse(0.2, 1.03, 0.085, 0.085), DVec2::X),
        (Kind::Ice, 1, ellipse(0.8, 1.03, 0.1, 0.08), DVec2::ZERO),
        (Kind::Sand, 3, ellipse(0.5, 0.2, 0.12, 0.08), DVec2::ZERO),
        (Kind::Wind, 2, rect(0.7, 0.08, 0.98, 0.34), DVec2::NEG_X),
    ];
    let spots = [(0.5, 1.6), (0.17, 0.52), (0.82, 0.24), (0.5, 0.2), (0.2, 0.24), (0.86, 0.78)];
    finish(t, &zones, &spots)
}
