//! Convierte el estado del juego en un cuadro 3D.
//!
//! La física usa x, y en la mesa y z hacia arriba, con y hacia el jugador. En pantalla,
//! y es la altura y z viene hacia el jugador: `(x, y, z)` pasa a `(x, z, y)`.
use game::{Game, Kind};
use glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4, vec2, vec3};
use glam::camera::rh::{proj::directx as proj, view as rh};
use physics::{Path, R, Shape};
use render::{Frame, Material, Mesh, Patch, rgb};

const BALLS: [u32; 10] = [
    0xfffaf0, 0xffb81c, 0x2356c4, 0xd9381e, 0x6b3fa0, 0xf0842c, 0x23875a, 0x7c2530, 0x1b1b1f, 0xffcb47,
];
const SUN: u32 = 0xffcb47;
const INK: u32 = 0x17323b;
const WHITE: u32 = 0xfffaf0;
/// Ancho del marco alrededor del área de juego.
const RIM: f32 = 0.1;
const FALL: f32 = 0.35;

#[derive(Clone, Copy)]
pub struct Aim {
    pub dir: DVec2,
    /// De 0 a 1.
    pub power: f64,
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    pub view_proj: Mat4,
}

impl Camera {
    /// La cámara más cercana que deja ver la mesa completa.
    pub fn fit(size: DVec2, aspect: f32) -> Self {
        let (w, h) = (size.x as f32, size.y as f32);
        let back = vec3(0.0, 0.87, 0.5).normalize();
        let proj = proj::perspective(0.5, aspect, 0.1, 40.0);
        let mut target = vec3(w / 2.0, 0.0, h / 2.0);
        let mut dist = 4.0f32;
        let mut cam = Camera { eye: Vec3::ZERO, view_proj: Mat4::IDENTITY };
        for _ in 0..24 {
            let eye = target + back * dist;
            cam = Camera { eye, view_proj: proj * rh::look_at_mat4(eye, target, Vec3::Y) };
            let (mut lo, mut hi) = (Vec2::splat(9.0), Vec2::splat(-9.0));
            for x in [-RIM, w + RIM] {
                for z in [-RIM, h + RIM] {
                    for y in [-0.1, 0.045] {
                        let p = cam.view_proj.project_point3(vec3(x, y, z)).truncate();
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
            let half = (hi - lo) / 2.0;
            // En vertical, un punto de pantalla equivale a más mesa por la inclinación.
            target.z -= (hi.y + lo.y) / 2.0 * dist * 0.28;
            dist *= 1.0 + (half.x.max(half.y) / 0.985 - 1.0) * 0.8;
        }
        cam
    }

    /// Punto de la mesa bajo un punto de pantalla (de -1 a 1, y hacia arriba).
    pub fn pick(&self, x: f32, y: f32) -> DVec2 {
        let inv = self.view_proj.inverse();
        let (a, b) = (inv.project_point3(vec3(x, y, 0.2)), inv.project_point3(vec3(x, y, 0.9)));
        let p = a + (b - a) * (a.y / (a.y - b.y));
        vec2(p.x, p.z).as_dvec2()
    }
}

/// Lo que solo le importa al dibujo: bolas cayendo y avance de las corrientes.
#[derive(Default)]
pub struct Scene {
    time: f32,
    last: Vec<(DVec2, bool)>,
    falling: Vec<(usize, f32, Vec2, Vec2)>,
    phase: Vec<f32>,
}

impl Scene {
    pub fn frame(&mut self, game: &Game, cam: &Camera, aim: Option<Aim>, dt: f32) -> Frame {
        let (world, table) = (&game.world, &game.world.table);
        self.time += dt;
        self.track(game, dt);
        let mut f = Frame::new(cam.view_proj, cam.eye, vec3(-0.45, 1.0, -0.3), rgb(SUN).truncate(), self.time);
        let (w, h) = (table.size.x as f32, table.size.y as f32);
        f.table = [w, h];
        f.pockets = table.pockets.iter().map(|p| [p.c.x as f32, p.c.y as f32, p.r as f32]).collect();
        f.patches = self.patches(game);

        // Mesa
        let plain = Material::Plain { gloss: 0.0 };
        cube(&mut f, Material::Ground, rgb(SUN), vec3(w / 2.0, -0.106, h / 2.0), vec3(12.0, 0.01, 12.0));
        cube(&mut f, Material::Cloth, rgb(WHITE), vec3(w / 2.0, -0.005, h / 2.0), vec3(w + 0.09, 0.01, h + 0.09));
        let (inner, top, bottom) = (0.034, 0.045, -0.1);
        let (y, tall, wide) = ((top + bottom) / 2.0, top - bottom, RIM - inner);
        for s in [-1.0, 1.0f32] {
            let x = if s < 0.0 { -inner - wide / 2.0 } else { w + inner + wide / 2.0 };
            let z = if s < 0.0 { -inner - wide / 2.0 } else { h + inner + wide / 2.0 };
            cube(&mut f, Material::Frame(true), rgb(WHITE), vec3(x, y, h / 2.0), vec3(wide, tall, h + 2.0 * RIM));
            cube(&mut f, Material::Frame(false), rgb(WHITE), vec3(w / 2.0, y, z), vec3(w + 2.0 * inner, tall, wide));
        }
        for p in &f.pockets.clone() {
            let m = Mat4::from_translation(vec3(p[0], -0.09, p[1])) * Mat4::from_scale(vec3(p[2], 0.134, p[2]));
            f.add(Mesh::Tube, Material::Hole, rgb(0x2b3a40), m);
            disc(&mut f, vec2(p[0], p[1]), -0.09, p[2], rgb(0x06090a));
        }
        for k in &table.walls {
            let (a, b) = (k.a.as_vec2(), k.b.as_vec2());
            let half = 0.017;
            // Las bandas del borde crecen hacia afuera; las de adentro van centradas.
            let out = if a.x == b.x && (a.x == 0.0 || a.x == w) {
                vec2(if a.x == 0.0 { -half } else { half }, 0.0)
            } else if a.y == b.y && (a.y == 0.0 || a.y == h) {
                vec2(0.0, if a.y == 0.0 { -half } else { half })
            } else {
                Vec2::ZERO
            };
            let edge = out != Vec2::ZERO;
            let thick = if edge { 2.0 * half } else { 0.012 };
            let color = if edge { rgb(0x0f4f60) } else { rgb(WHITE) };
            beam(&mut f, a + out, b + out, 0.02, vec2(thick, 0.04), plain, color);
            if !edge {
                beam(&mut f, a, b, 0.043, vec2(thick, 0.006), plain, rgb(0xd9381e));
            }
        }
        let shiny = Material::Plain { gloss: 0.6 };
        for p in &table.posts {
            let (c, r) = (p.c.as_vec2(), p.r as f32);
            pillar(&mut f, c, 0.0, 0.066, r, shiny, rgb(INK));
            pillar(&mut f, c, 0.066, 0.006, r * 0.6, shiny, rgb(SUN));
        }
        for m in &table.movers {
            let (c, r) = (m.at(world.time).as_vec2(), m.r as f32);
            match m.path {
                // Los brazos pasan por encima de las bolas: solo chocan las puntas.
                Path::Orbit { c: hub, .. } => {
                    beam(&mut f, hub.as_vec2(), c, 0.072, vec2(0.016, 0.01), shiny, rgb(WHITE));
                    pillar(&mut f, hub.as_vec2(), 0.0, 0.084, 0.02, shiny, rgb(SUN));
                }
                Path::Slide { a, b, .. } => {
                    beam(&mut f, a.as_vec2(), b.as_vec2(), 0.0, vec2(0.014, 0.002), plain, rgb(0x0a3642));
                }
            }
            pillar(&mut f, c, 0.0, 0.08, r, shiny, rgb(0xd9381e));
            pillar(&mut f, c, 0.08, 0.005, r * 0.6, shiny, rgb(WHITE));
        }

        // Bolas
        let r = R as f32;
        for (i, b) in world.balls.iter().enumerate().filter(|(_, b)| b.on_table) {
            let q = b.rot.as_quat();
            // Cambiar de ejes refleja el espacio, por eso el giro cambia de signo.
            let q = Quat::from_xyzw(-q.x, -q.z, -q.y, q.w);
            ball(&mut f, i, b.pos.as_vec2(), r, q);
        }
        for &(i, t, from, to) in &self.falling {
            let k = (t / FALL).min(1.0);
            ball(&mut f, i, from.lerp(to, k.sqrt()), r - 0.09 * k * k, Quat::from_rotation_x(k * 3.0));
        }

        // Guías
        if let (true, Some(t)) = (game.ready(), game.target()) {
            let pulse = 1.55 + 0.12 * (self.time * 4.0).sin();
            ring(&mut f, world.balls[t].pos.as_vec2(), r * pulse, rgb(SUN));
        }
        if let Some(aim) = aim.filter(|a| a.power > 0.0 && game.ready()) {
            self.aim(&mut f, game, aim);
        }
        f
    }

    fn aim(&self, f: &mut Frame, game: &Game, aim: Aim) {
        let (from, d, r) = (game.world.balls[0].pos.as_vec2(), aim.dir.as_vec2(), R as f32);
        let (dist, hit) = game.world.ray(0, aim.dir);
        let ghost = from + d * dist as f32;
        let mut s = r + 0.025;
        while s < dist as f32 - r {
            disc(f, from + d * s, 0.002, 0.0045, rgb(WHITE));
            s += 0.032;
        }
        ring(f, ghost, r, rgb(WHITE));
        if let Some(i) = hit {
            let p = game.world.balls[i].pos.as_vec2();
            let n = (p - ghost).normalize_or_zero();
            beam(f, p + n * r * 1.2, p + n * 0.14, 0.002, vec2(0.006, 0.001), Material::Unlit, rgb(WHITE));
        }
        let tip = from - d * (r + 0.012 + aim.power as f32 * 0.13);
        let axis = vec3(-d.x, 0.13, -d.y).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Y, axis);
        let base = vec3(tip.x, r, tip.y);
        let mut part = |a: f32, b: f32, rad: f32, color| {
            let m = Mat4::from_scale_rotation_translation(vec3(rad, b - a, rad), turn, base + axis * a);
            f.add(Mesh::Cylinder, Material::Plain { gloss: 0.5 }, color, m);
        };
        part(0.0, 0.008, 0.0062, rgb(0x2356c4));
        part(0.008, 0.03, 0.0065, rgb(WHITE));
        part(0.03, 0.42, 0.0075, rgb(0xe3a857));
        part(0.42, 0.72, 0.0095, rgb(0xd9381e));
    }

    fn patches(&mut self, game: &Game) -> Vec<Patch> {
        let world = &game.world;
        let zones = world.table.zones.iter().zip(&game.kinds).enumerate();
        zones
            .map(|(i, (z, &(kind, force)))| {
                let (c, half, round) = match z.shape {
                    Shape::Rect { min, max } => ((min + max) / 2.0, (max - min) / 2.0, 0.0),
                    Shape::Ellipse { center, radii } => (center, radii, 1.0),
                };
                let id = match kind {
                    Kind::Sand => 0.0,
                    Kind::Oil => 1.0,
                    Kind::Water => 2.0,
                    Kind::Wind => 3.0,
                    Kind::Ice => 4.0,
                };
                let s = &z.surface;
                let dir = if kind == Kind::Oil {
                    DVec2::new(s.curl.signum(), 0.0)
                } else {
                    (s.push + s.flow).normalize_or_zero()
                };
                let gust = s.gust_at(world.time) as f32;
                Patch {
                    geom: Vec4::new(c.x as f32, c.y as f32, half.x as f32, half.y as f32),
                    kind: Vec4::new(id, round, force as f32, gust),
                    dir: Vec4::new(dir.x as f32, dir.y as f32, self.phase[i], 0.0),
                }
            })
            .collect()
    }

    fn track(&mut self, game: &Game, dt: f32) {
        let world = &game.world;
        let now: Vec<_> = world.balls.iter().map(|b| (b.pos, b.on_table)).collect();
        if self.last.len() == now.len() {
            for (i, (a, b)) in self.last.iter().zip(&now).enumerate() {
                if a.1 && !b.1 {
                    self.falling.push((i, 0.0, a.0.as_vec2(), b.0.as_vec2()));
                }
            }
        }
        self.last = now;
        for b in &mut self.falling {
            b.1 += dt;
        }
        self.falling.retain(|b| b.1 < FALL);
        self.phase.resize(world.table.zones.len(), 0.0);
        for ((p, z), k) in self.phase.iter_mut().zip(&world.table.zones).zip(&game.kinds) {
            let force = k.1 as f32;
            *p += dt * match k.0 {
                Kind::Water => 0.6 + 0.6 * force,
                Kind::Wind => (0.3 + 1.1 * force) * z.surface.gust_at(world.time) as f32,
                _ => 0.12 * force,
            };
        }
    }
}

fn cube(f: &mut Frame, m: Material, color: Vec4, c: Vec3, size: Vec3) {
    f.add(Mesh::Cube, m, color, Mat4::from_translation(c) * Mat4::from_scale(size));
}
/// Barra horizontal entre dos puntos de la mesa; `size` es ancho y alto.
fn beam(f: &mut Frame, a: Vec2, b: Vec2, y: f32, size: Vec2, m: Material, color: Vec4) {
    let (d, c) = (b - a, (a + b) / 2.0);
    let model = Mat4::from_translation(vec3(c.x, y, c.y))
        * Mat4::from_rotation_y(-d.y.atan2(d.x))
        * Mat4::from_scale(vec3(d.length(), size.y, size.x));
    f.add(Mesh::Cube, m, color, model);
}
fn pillar(f: &mut Frame, c: Vec2, y: f32, tall: f32, r: f32, m: Material, color: Vec4) {
    let model = Mat4::from_translation(vec3(c.x, y, c.y)) * Mat4::from_scale(vec3(r, tall, r));
    f.add(Mesh::Cylinder, m, color, model);
}
fn disc(f: &mut Frame, c: Vec2, y: f32, r: f32, color: Vec4) {
    pillar(f, c, y, 0.0005, r, Material::Unlit, color);
}
fn ring(f: &mut Frame, c: Vec2, r: f32, color: Vec4) {
    let model = Mat4::from_translation(vec3(c.x, 0.003, c.y)) * Mat4::from_scale(vec3(r, 1.0, r));
    f.add(Mesh::Ring, Material::Unlit, color, model);
}
fn ball(f: &mut Frame, i: usize, c: Vec2, y: f32, rot: Quat) {
    let model = Mat4::from_scale_rotation_translation(Vec3::splat(R as f32), rot, vec3(c.x, y, c.y));
    f.add(Mesh::Sphere, Material::Ball(i as u32), rgb(BALLS[i % 10]), model);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_camara_ve_toda_la_mesa_y_apunta_bien() {
        let size = DVec2::new(1.0, 1.8);
        for aspect in [0.45, 0.6, 0.8, 1.6] {
            let cam = Camera::fit(size, aspect);
            let mut reach = 0.0f32;
            for (x, y) in [(-0.1, -0.1), (1.1, -0.1), (-0.1, 1.9), (1.1, 1.9), (0.3, 1.4)] {
                let s = cam.view_proj.project_point3(vec3(x, 0.0, y));
                assert!(s.x.abs() <= 1.0 && s.y.abs() <= 1.0, "{aspect} {s}");
                reach = reach.max(s.x.abs()).max(s.y.abs());
                let p = cam.pick(s.x, s.y).as_vec2();
                assert!(p.distance(vec2(x, y)) < 1e-2, "{p}");
            }
            assert!(reach > 0.9, "{aspect} {reach}");
        }
    }
}
