//! Puente entre el juego y la vista 2D del navegador.
#![cfg(target_arch = "wasm32")]
use game::{Game, Kind, LEVELS};
use glam::dvec2;
use physics::{DT, Path, Relief, Shape};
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

    /// Avanza `secs` y devuelve [choque de bolas, banda, metidas, blanca, fuera de orden, hueco, aterrizaje].
    pub fn advance(&mut self, secs: f64) -> Vec<f64> {
        let mut out = vec![0.0; 7];
        self.acc += secs.min(0.1);
        while self.acc >= DT {
            self.acc -= DT;
            let r = self.game.step();
            out[0] = f64::max(out[0], r.ball_hit);
            out[1] = f64::max(out[1], r.cushion_hit);
            out[2] += r.potted as f64;
            out[3] += r.scratch as u8 as f64;
            out[4] += r.wrong as u8 as f64;
            out[5] += r.fell as u8 as f64;
            out[6] = f64::max(out[6], r.landed);
        }
        out
    }

    /// `pull`: cuánto se jaló el taco, de 0 a 1.
    pub fn shoot(&mut self, dx: f64, dy: f64, pull: f64, side: f64, top: f64) -> bool {
        self.game.shoot(dvec2(dx, dy), game::strength(pull), side, top)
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

    /// Estrellas que da un puntaje en este nivel.
    pub fn stars(&self, score: u32) -> u32 {
        game::stars(score, LEVELS[self.game.level].par)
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
                Kind::Ice => "ice",
                Kind::Water => "water",
                Kind::Wind => "wind",
            };
            let (shape, a, b) = match z.shape {
                Shape::Rect { min, max } => ("rect", min, max - min),
                Shape::Ellipse { center, radii } => ("ellipse", center, radii),
            };
            let mut p = (z.surface.push + z.surface.flow).normalize_or_zero();
            p.x += z.surface.curl.signum() * (z.surface.curl != 0.0) as u8 as f64;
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
        let pits: Vec<_> =
            t.pits.iter().map(|q| format!("[{},{},{},{}]", q[0].x, q[0].y, q[1].x, q[1].y)).collect();
        let reliefs: Vec<_> = t
            .reliefs
            .iter()
            .map(|r| match r {
                Relief::Bump { c, radii, h } => format!("[0,{},{},{},{},{h}]", c.x, c.y, radii.x, radii.y),
                Relief::Mesa { min, max, ramp, h } => {
                    format!("[{ramp},{},{},{},{},{h}]", min.x, min.y, max.x, max.y)
                }
                Relief::Ramp { a, b, half, h } => {
                    let (lo, hi) = (a.min(*b), a.max(*b));
                    let side = (*b - *a).normalize().perp().abs() * *half;
                    let (lo, hi) = (lo - side, hi + side);
                    format!("[0.001,{},{},{},{},{h}]", lo.x, lo.y, hi.x, hi.y)
                }
            })
            .collect();
        format!(
            r#"{{"id":"{}","name":"{}","hint":"{}","movers":[{}],"reliefs":[{}],"pits":[{}],"par":{},"count":{},"w":{},"h":{},"walls":[{}],"posts":[{}],"pockets":[{}],"zones":[{zones}]}}"#,
            l.id, l.name, l.hint, movers.join(","), reliefs.join(","), pits.join(","), l.par, LEVELS.len(), t.size.x, t.size.y, walls.join(","), circles(&t.posts), circles(&t.pockets)
        )
    }
}

/// Vista 3D sobre un canvas con WebGL.
#[wasm_bindgen]
pub struct View3d {
    renderer: render::Renderer,
    rig: view::Rig,
    camera: view::Camera,
    scene: view::Scene,
}

#[wasm_bindgen]
impl View3d {
    pub async fn create(canvas: web_sys::HtmlCanvasElement, digits: Vec<u8>) -> Result<View3d, JsError> {
        let size = (canvas.width(), canvas.height());
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas))?;
        let renderer = render::Renderer::new(&instance, surface, size, &digits)
            .await
            .map_err(|e| JsError::new(&e))?;
        let camera = view::Rig::default().update(&game::Game::new(0), renderer.aspect(), 0.0);
        Ok(View3d { renderer, rig: Default::default(), camera, scene: Default::default() })
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.renderer.resize(w, h);
    }

    /// Olvida lo que se estaba animando, al cambiar de nivel.
    pub fn reset(&mut self) {
        self.scene = Default::default();
    }

    /// `calm`: la cámara salta a su lugar en vez de deslizarse.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, app: &App, dt: f32, calm: bool, dx: f64, dy: f64, pull: f64, side: f64, top: f64) {
        self.camera = self.rig.update(&app.game, self.renderer.aspect(), if calm { 10.0 } else { dt });
        if let Some(mesh) = self.scene.terrain(&app.game) {
            self.renderer.set_terrain(&mesh);
        }
        let aim = view::Aim { dir: dvec2(dx, dy), pull, side, top };
        let frame = self.scene.frame(&app.game, &self.camera, Some(aim), dt);
        self.renderer.draw(&frame);
    }

    /// Dirección de tiro para un arrastre en pixeles.
    pub fn aim(&self, app: &App, dx: f32, dy: f32) -> Vec<f64> {
        self.camera.drag(app.game.world.balls[0].pos, dx, dy).to_array().to_vec()
    }

    /// 0 inclinada, 1 desde arriba, 2 desde la blanca.
    pub fn preset(&mut self, app: &App, n: u32) {
        let preset = [view::Preset::Tilt, view::Preset::Top, view::Preset::Cue][n as usize % 3];
        self.rig.set(preset, &app.game);
    }

    pub fn nudge(&mut self, yaw: f32, pitch: f32, zoom: f32) {
        self.rig.nudge(yaw, pitch, zoom);
    }
}
