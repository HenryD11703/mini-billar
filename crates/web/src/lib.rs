//! Puente entre el juego y la vista 2D del navegador.
use game::{Game, Kind, LEVELS};
use glam::dvec2;
use physics::{DT, Path, Shape};
use std::fmt::Write;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct App {
    game: Game,
    acc: f64,
}

#[wasm_bindgen]
impl App {
    #[wasm_bindgen(constructor)]
    pub fn new(level: usize) -> App {
        App { game: Game::new(level), acc: 0.0 }
    }

    /// Avanza `secs` y devuelve [choque de bolas, banda, metidas, blanca, fuera de orden].
    pub fn advance(&mut self, secs: f64) -> Vec<f64> {
        let mut out = vec![0.0; 5];
        self.acc += secs.min(0.1);
        while self.acc >= DT {
            self.acc -= DT;
            let r = self.game.step();
            out[0] = f64::max(out[0], r.ball_hit);
            out[1] = f64::max(out[1], r.cushion_hit);
            out[2] += r.potted as f64;
            out[3] += r.scratch as u8 as f64;
            out[4] += r.wrong as u8 as f64;
        }
        out
    }

    pub fn shoot(&mut self, dx: f64, dy: f64, power: f64, side: f64, top: f64) -> bool {
        self.game.shoot(dvec2(dx, dy), power, side, top)
    }

    /// x, y y en mesa (0 o 1) de cada bola.
    pub fn balls(&self) -> Vec<f64> {
        let b = &self.game.world.balls;
        b.iter().flat_map(|b| [b.pos.x, b.pos.y, b.on_table as u8 as f64]).collect()
    }

    /// [distancia, bola tocada o -1]
    pub fn ray(&self, dx: f64, dy: f64) -> Vec<f64> {
        let (d, hit) = self.game.world.ray(0, dvec2(dx, dy));
        vec![d, hit.map_or(-1.0, |i| i as f64)]
    }

    /// x, y de cada poste móvil.
    pub fn movers(&self) -> Vec<f64> {
        let w = &self.game.world;
        w.table.movers.iter().map(|m| m.at(w.time)).flat_map(|p| [p.x, p.y]).collect()
    }
    /// Fuerza actual del viento de cada zona, de 0 a 1.
    pub fn gusts(&self) -> Vec<f64> {
        let w = &self.game.world;
        w.table.zones.iter().map(|z| z.surface.gust_at(w.time)).collect()
    }

    pub fn ready(&self) -> bool {
        self.game.ready()
    }
    pub fn won(&self) -> bool {
        self.game.won()
    }
    pub fn target(&self) -> usize {
        self.game.target().unwrap_or(0)
    }
    pub fn score(&self) -> u32 {
        self.game.score()
    }

    /// Geometría del nivel en JSON.
    pub fn level(&self) -> String {
        let (l, t) = (&LEVELS[self.game.level], &self.game.world.table);
        let circles = |v: &[physics::Circle]| {
            v.iter().map(|c| format!("[{},{},{}]", c.c.x, c.c.y, c.r)).collect::<Vec<_>>().join(",")
        };
        let walls: Vec<_> =
            t.walls.iter().map(|w| format!("[{},{},{},{}]", w.a.x, w.a.y, w.b.x, w.b.y)).collect();
        let mut zones = String::new();
        for (z, (k, force)) in t.zones.iter().zip(&self.game.kinds) {
            let kind = match k {
                Kind::Sand => "sand",
                Kind::Oil => "oil",
                Kind::Water => "water",
                Kind::Wind => "wind",
            };
            let (shape, a, b) = match z.shape {
                Shape::Rect { min, max } => ("rect", min, max - min),
                Shape::Ellipse { center, radii } => ("ellipse", center, radii),
            };
            let p = (z.surface.push + z.surface.flow).normalize_or_zero();
            let sep = if zones.is_empty() { "" } else { "," };
            let _ = write!(
                zones,
                r#"{sep}{{"kind":"{kind}","shape":"{shape}","g":[{},{},{},{}],"force":{force},"dir":[{},{}]}}"#,
                a.x, a.y, b.x, b.y, p.x, p.y
            );
        }
        let movers: Vec<_> = t
            .movers
            .iter()
            .map(|m| match m.path {
                Path::Orbit { c, .. } => format!("[{},{},{}]", m.r, c.x, c.y),
                Path::Slide { a, b, .. } => format!("[{},{},{},{},{}]", m.r, a.x, a.y, b.x, b.y),
            })
            .collect();
        format!(
            r#"{{"name":"{}","hint":"{}","movers":[{}],"par":{},"count":{},"w":{},"h":{},"walls":[{}],"posts":[{}],"pockets":[{}],"zones":[{zones}]}}"#,
            l.name, l.hint, movers.join(","), l.par, LEVELS.len(), t.size.x, t.size.y, walls.join(","), circles(&t.posts), circles(&t.pockets)
        )
    }
}
