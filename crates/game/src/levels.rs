use glam::{DVec2, dvec2};
use physics::{CLOTH, Circle, Shape, Surface, Table, Wall, Zone};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Sand,
    Oil,
    Water,
    Wind,
}

impl Kind {
    pub fn surface(self, push: DVec2) -> Surface {
        match self {
            Kind::Sand => Surface { slide: 0.5, roll: 0.13, ..CLOTH },
            Kind::Oil => Surface { slide: 0.012, roll: 0.004, ..CLOTH },
            Kind::Water => Surface { slide: 0.12, roll: 0.02, drag: 1.3, push },
            Kind::Wind => Surface { push, ..CLOTH },
        }
    }
}

type Built = (Table, Vec<Kind>, Vec<DVec2>);

pub struct Level {
    pub name: &'static str,
    pub par: u32,
    pub build: fn() -> Built,
}

pub const LEVELS: [Level; 3] = [
    Level { name: "Paño limpio", par: 4, build: clean },
    Level { name: "Arena y aceite", par: 5, build: sand_oil },
    Level { name: "Río con viento", par: 6, build: river },
];

const W: f64 = 1.0;
const H: f64 = 1.8;

/// Mesa rectangular con seis troneras.
fn table() -> Table {
    let (c, s) = (0.085, 0.065);
    let m = H / 2.0;
    let w = |ax, ay, bx, by| Wall { a: dvec2(ax, ay), b: dvec2(bx, by) };
    let mut walls = vec![w(c, 0.0, W - c, 0.0), w(c, H, W - c, H)];
    for x in [0.0, W] {
        walls.push(w(x, c, x, m - s));
        walls.push(w(x, m + s, x, H - c));
    }
    let mut pockets = vec![];
    for (x, out) in [(0.0, -0.03), (W, W + 0.03)] {
        for y in [0.0, H] {
            pockets.push(Circle { c: dvec2(x, y), r: 0.07 });
        }
        pockets.push(Circle { c: dvec2(out, m), r: 0.052 });
    }
    Table { size: dvec2(W, H), walls, pockets, ..Default::default() }
}

fn ellipse(x: f64, y: f64, rx: f64, ry: f64) -> Shape {
    Shape::Ellipse { center: dvec2(x, y), radii: dvec2(rx, ry) }
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
    Shape::Rect { min: dvec2(x0, y0), max: dvec2(x1, y1) }
}
fn finish(mut t: Table, zones: &[(Kind, Shape, DVec2)], spots: &[(f64, f64)]) -> Built {
    t.zones = zones.iter().map(|z| Zone { shape: z.1, surface: z.0.surface(z.2) }).collect();
    let spots = spots.iter().map(|p| dvec2(p.0, p.1)).collect();
    (t, zones.iter().map(|z| z.0).collect(), spots)
}

fn clean() -> Built {
    finish(table(), &[], &[(0.5, 1.4), (0.3, 0.75), (0.72, 0.42), (0.45, 0.28)])
}

fn sand_oil() -> Built {
    let mut t = table();
    t.posts.push(Circle { c: dvec2(0.5, 0.9), r: 0.04 });
    let zones = [
        (Kind::Sand, ellipse(0.27, 0.62, 0.2, 0.17), DVec2::ZERO),
        (Kind::Oil, ellipse(0.7, 1.05, 0.21, 0.25), DVec2::ZERO),
        (Kind::Sand, ellipse(0.8, 0.22, 0.14, 0.12), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.7, 0.72), (0.27, 0.6), (0.55, 0.25)])
}

fn river() -> Built {
    let mut t = table();
    for (x, y) in [(0.3, 0.72), (0.7, 1.24)] {
        t.posts.push(Circle { c: dvec2(x, y), r: 0.035 });
    }
    t.walls.push(Wall { a: dvec2(0.42, 0.42), b: dvec2(0.62, 0.42) });
    let zones = [
        (Kind::Water, rect(0.0, 0.84, W, 1.12), dvec2(1.1, 0.0)),
        (Kind::Wind, rect(0.0, 0.46, W, 0.8), dvec2(-1.0, 0.0)),
        (Kind::Sand, ellipse(0.16, 0.24, 0.12, 0.11), DVec2::ZERO),
        (Kind::Oil, ellipse(0.75, 0.24, 0.16, 0.12), DVec2::ZERO),
    ];
    finish(t, &zones, &[(0.5, 1.5), (0.35, 1.26), (0.65, 0.62), (0.52, 0.25)])
}
