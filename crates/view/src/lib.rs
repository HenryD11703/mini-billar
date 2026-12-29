//! Convierte el estado del juego en un cuadro 3D.
//!
//! La física usa x, y en la mesa y z hacia arriba, con y hacia el jugador. En pantalla,
//! y es la altura y z viene hacia el jugador: `(x, y, z)` pasa a `(x, z, y)`.
use game::{Game, Kind};
use glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4, vec2, vec3};
use glam::camera::rh::{proj::directx as proj, view as rh};
use physics::{Path, R, Relief, Shape, TALL, Table, WALL_TOP, World};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use render::{Frame, Material, Mesh, Patch, Vertex, rgb};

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
    /// Cuánto se jaló el taco, de 0 a 1.
    pub pull: f64,
    pub side: f64,
    pub top: f64,
}

/// Vista ya calculada para un cuadro.
#[derive(Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    pub view_proj: Mat4,
    aspect: f32,
}

/// Dónde quiere estar la cámara. Con acercamiento 1 se ve la mesa completa;
/// al acercar, el centro se mueve hacia la blanca.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// Vuelta alrededor de la mesa; 0 es desde el lado del jugador.
    pub yaw: f32,
    /// Inclinación: 90° es desde arriba.
    pub pitch: f32,
    pub zoom: f32,
}

const TILT: Pose = Pose { yaw: 0.0, pitch: 1.05, zoom: 1.0 };
const TOP: Pose = Pose { yaw: 0.0, pitch: FRAC_PI_2, zoom: 1.0 };
const FOV: f32 = 0.5;

impl Pose {
    fn clamped(self) -> Self {
        Pose { yaw: self.yaw, pitch: self.pitch.clamp(0.4, FRAC_PI_2), zoom: self.zoom.clamp(1.0, 3.5) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preset {
    Tilt,
    Top,
    /// Detrás de la blanca, mirando a la bola que sigue.
    Cue,
}

/// Cámara que el jugador puede mover.
pub struct Rig {
    pose: Pose,
    goal: Pose,
    focus: Vec2,
    preset: Option<Preset>,
    was_ready: bool,
    placed: bool,
}

impl Default for Rig {
    fn default() -> Self {
        let preset = Some(Preset::Tilt);
        Rig { pose: TILT, goal: TILT, focus: Vec2::ZERO, preset, was_ready: false, placed: false }
    }
}

impl Rig {
    pub fn set(&mut self, preset: Preset, game: &Game) {
        self.preset = Some(preset);
        self.goal = match preset {
            Preset::Tilt => TILT,
            Preset::Top => TOP,
            Preset::Cue => behind_cue(game),
        };
        // Dar la vuelta por el lado corto.
        self.pose.yaw = self.goal.yaw + wrap(self.pose.yaw - self.goal.yaw);
    }

    /// Movimiento con los dedos o el ratón; `zoom` multiplica.
    pub fn nudge(&mut self, yaw: f32, pitch: f32, zoom: f32) {
        self.preset = None;
        self.pose.yaw += yaw;
        self.pose.pitch += pitch;
        self.pose.zoom *= zoom;
        self.pose = self.pose.clamped();
        self.goal = self.pose;
    }

    pub fn update(&mut self, game: &Game, aspect: f32, dt: f32) -> Camera {
        let ready = game.ready();
        if ready && !self.was_ready && self.preset == Some(Preset::Cue) {
            self.set(Preset::Cue, game);
        }
        self.was_ready = ready;
        let cue = game.world.balls[0];
        let k = 1.0 - (-dt * 6.0).exp();
        if cue.on_table {
            let to = cue.pos.as_vec2();
            self.focus = if self.placed { self.focus.lerp(to, k) } else { to };
            self.placed = true;
        }
        self.pose.yaw += (self.goal.yaw - self.pose.yaw) * k;
        self.pose.pitch += (self.goal.pitch - self.pose.pitch) * k;
        self.pose.zoom += (self.goal.zoom - self.pose.zoom) * k;
        Camera::new(game.world.table.size, aspect, self.pose, self.focus)
    }
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

fn behind_cue(game: &Game) -> Pose {
    let from = game.world.balls[0].pos;
    let to = game.target().map_or(game.world.table.size / 2.0, |t| game.world.balls[t].pos);
    let d = (from - to).as_vec2();
    Pose { yaw: d.x.atan2(d.y), pitch: 0.55, zoom: 1.9 }
}

impl Camera {
    pub fn new(size: DVec2, aspect: f32, pose: Pose, focus: Vec2) -> Self {
        let (w, h) = (size.x as f32, size.y as f32);
        let ((sy, cy), (sp, cp)) = (pose.yaw.sin_cos(), pose.pitch.sin_cos());
        let back = vec3(sy * cp, sp, cy * cp);
        let up = vec3(-sy * sp, cp, -cy * sp);
        let (right, ahead) = (vec3(cy, 0.0, -sy), vec3(-sy, 0.0, -cy));
        let proj = proj::perspective(FOV, aspect, 0.1, 40.0);
        let look = |target: Vec3, dist: f32| {
            let eye = target + back * dist;
            Camera { eye, view_proj: proj * rh::look_at_mat4(eye, target, up), aspect }
        };
        let mut target = vec3(w / 2.0, 0.0, h / 2.0);
        let mut dist = 5.0f32;
        let tan = (FOV / 2.0).tan();
        for _ in 0..24 {
            let cam = look(target, dist);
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
            let (mid, half) = ((hi + lo) / 2.0, (hi - lo) / 2.0);
            target += (right * mid.x * aspect + ahead * mid.y / sp) * tan * dist * 0.8;
            dist *= 1.0 + (half.x.max(half.y) / 0.985 - 1.0) * 0.7;
            dist = dist.clamp(1.5, 20.0);
        }
        let near = 1.0 - 1.0 / pose.zoom;
        look(target.lerp(vec3(focus.x, 0.0, focus.y), near), dist / pose.zoom)
    }

    /// Dirección en la mesa que corresponde a un arrastre en pixeles (y hacia abajo),
    /// vista desde el punto `at`. Así el taco sigue al dedo con cualquier cámara.
    pub fn drag(&self, at: DVec2, dx: f32, dy: f32) -> DVec2 {
        let on = |p: Vec2| {
            let q = self.view_proj.project_point3(vec3(p.x, 0.0, p.y));
            vec2(q.x * self.aspect, -q.y)
        };
        let (p, e) = (at.as_vec2(), 0.01);
        let o = on(p);
        let (a, b) = (on(p + Vec2::X * e) - o, on(p + Vec2::Y * e) - o);
        let det = a.perp_dot(b);
        if det.abs() < 1e-12 {
            return DVec2::ZERO;
        }
        let d = vec2(dx, dy);
        (vec2(d.perp_dot(b), a.perp_dot(d)) / det).normalize_or_zero().as_dvec2()
    }
}

/// Lo que solo le importa al dibujo: bolas cayendo y avance de las corrientes.
#[derive(Default)]
pub struct Scene {
    time: f32,
    last: Vec<(Vec3, bool)>,
    /// Bola, tiempo, de dónde y hacia dónde.
    falling: Vec<(usize, f32, Vec3, Vec2)>,
    phase: Vec<f32>,
    built: Option<usize>,
}

impl Scene {
    /// Malla del paño, solo cuando cambia el nivel.
    pub fn terrain(&mut self, game: &Game) -> Option<Vec<Vertex>> {
        if self.built == Some(game.level) {
            return None;
        }
        self.built = Some(game.level);
        let table = &game.world.table;
        // Las rampas se dibujan aparte porque tienen cortes.
        let mut smooth = table.clone();
        smooth.reliefs.retain(|r| !matches!(r, Relief::Ramp { .. }));
        let over = 0.045;
        let cell = if smooth.reliefs.is_empty() { 0.3 } else { 0.0125 };
        let size = table.size + 2.0 * over;
        let n = (size / cell).ceil();
        let vertex = |i: f64, j: f64| {
            let p = DVec2::new(i, j) / n * size - over;
            let (y, g) = ground(&smooth, p);
            [[p.x as f32, y as f32, p.y as f32], normal(g).to_array()]
        };
        let mut out = vec![];
        for i in 0..n.x as usize {
            for j in 0..n.y as usize {
                let (i, j) = (i as f64, j as f64);
                let q = [(i, j), (i, j + 1.0), (i + 1.0, j + 1.0), (i + 1.0, j)];
                for k in [0, 1, 2, 0, 2, 3] {
                    out.push(vertex(q[k].0, q[k].1));
                }
            }
        }
        Some(out)
    }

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
        f.add(Mesh::Terrain, Material::Cloth, rgb(WHITE), Mat4::IDENTITY);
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
        self.jumps(&mut f, table);
        // Las bandas llegan justo a la altura que una bola debe librar.
        let tall = (WALL_TOP * TALL) as f32;
        for k in table.walls.iter().filter(|w| !w.face) {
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
            beam(&mut f, a + out, b + out, tall / 2.0 - 0.003, vec2(thick, tall - 0.006), plain, color);
            if !edge {
                beam(&mut f, a, b, tall - 0.003, vec2(thick, 0.006), plain, rgb(0xd9381e));
            }
        }
        let shiny = Material::Plain { gloss: 0.6 };
        for p in &table.posts {
            let (c, r) = (p.c.as_vec2(), p.r as f32);
            let y = ground(table, p.c).0 as f32;
            pillar(&mut f, c, -0.03, 0.096 + y, r, shiny, rgb(INK));
            pillar(&mut f, c, 0.066 + y, 0.006, r * 0.6, shiny, rgb(SUN));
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
            ball(&mut f, i, center(world, i), q);
        }
        for &(i, t, from, to) in &self.falling {
            let k = (t / FALL).min(1.0);
            let p = vec2(from.x, from.z).lerp(to, k.sqrt());
            ball(&mut f, i, vec3(p.x, from.y - 0.14 * k * k, p.y), Quat::from_rotation_x(k * 3.0));
        }

        // Guías
        if let (true, Some(t)) = (game.ready(), game.target()) {
            let pulse = 1.55 + 0.12 * (self.time * 4.0).sin();
            ring(&mut f, table, world.balls[t].pos.as_vec2(), r * pulse, rgb(SUN));
        }
        if let Some(aim) = aim.filter(|a| a.pull > 0.0 && game.ready()) {
            self.aim(&mut f, game, aim);
        }
        f
    }

    /// Rampas y huecos.
    fn jumps(&self, f: &mut Frame, table: &Table) {
        let plain = Material::Plain { gloss: 0.0 };
        for r in &table.reliefs {
            if let Relief::Ramp { a, b, half, h } = *r {
                let (len, d) = (a.distance(b), (b - a).as_vec2());
                let size = vec3(len as f32, (h * TALL) as f32, 2.0 * half as f32);
                let turn = Quat::from_rotation_y(-d.y.atan2(d.x));
                let at = vec3(a.x as f32, 0.0005, a.y as f32);
                let m = Mat4::from_scale_rotation_translation(size, turn, at);
                f.add(Mesh::Wedge, Material::Ramp((len / (2.0 * half)) as f32), rgb(0xf0842c), m);
            }
        }
        for q in &table.pits {
            let (lo, hi) = (q[0].as_vec2(), q[1].as_vec2());
            f.pits.push([lo.x, lo.y, hi.x, hi.y]);
            let (mid, size) = ((lo + hi) / 2.0, hi - lo);
            cube(f, Material::Unlit, rgb(0x05080c), vec3(mid.x, -0.097, mid.y), vec3(size.x, 0.004, size.y));
            for (p, s) in [
                (vec2(mid.x, lo.y), vec2(size.x, 0.004)),
                (vec2(mid.x, hi.y), vec2(size.x, 0.004)),
                (vec2(lo.x, mid.y), vec2(0.004, size.y)),
                (vec2(hi.x, mid.y), vec2(0.004, size.y)),
            ] {
                // Pared que se oscurece hacia abajo y un borde rojo de aviso.
                for k in 0..4 {
                    let shade = [0x2f5f6e, 0x1c3d49, 0x10252d, 0x08131a][k];
                    let y = -0.012 - 0.0235 * k as f32;
                    cube(f, Material::Unlit, rgb(shade), vec3(p.x, y, p.y), vec3(s.x, 0.0235, s.y));
                }
                cube(f, plain, rgb(0xd9381e), vec3(p.x, 0.0006, p.y), vec3(s.x + 0.006, 0.002, s.y + 0.006));
            }
        }
    }

    fn aim(&self, f: &mut Frame, game: &Game, aim: Aim) {
        let (from, d, r) = (game.world.balls[0].pos.as_vec2(), aim.dir.as_vec2(), R as f32);
        let table = &game.world.table;
        let guide = game.preview(aim.dir, game::strength(aim.pull), aim.side, aim.top);
        let total: f64 = guide.path.windows(2).map(|w| w[0].truncate().distance(w[1].truncate())).sum();
        // Puntos a distancia pareja; si la guía se corta, se van achicando.
        let end = if guide.hit.is_some() && !guide.lost { total - R } else { total };
        let (mut gone, mut next) = (0.0, R + 0.025);
        for w in guide.path.windows(2) {
            let step = w[0].truncate().distance(w[1].truncate());
            while step > 0.0 && next <= gone + step && next < end {
                let left = ((total - next) / 0.22).min(1.0) as f32;
                let size = if guide.cut { 0.0018 + 0.0032 * left } else { 0.005 };
                let p = w[0].lerp(w[1], (next - gone) / step);
                if p.z > table.ground(p.truncate()).0 + 0.002 {
                    let c = vec3(p.x as f32, (R + p.z * TALL) as f32, p.y as f32);
                    let m = Mat4::from_scale_rotation_translation(Vec3::splat(0.0055), Quat::IDENTITY, c);
                    f.add(Mesh::Sphere, Material::Unlit, rgb(SUN), m);
                } else {
                    dot(f, table, p.truncate().as_vec2(), size);
                }
                next += 0.03;
            }
            gone += step;
        }
        if let (true, Some(p)) = (guide.lost, guide.path.last()) {
            ring(f, table, p.truncate().as_vec2(), r, rgb(0xff4a2e));
        }
        if let Some(hit) = guide.hit {
            ring(f, table, hit.at.as_vec2(), r, rgb(WHITE));
            if let Some((i, dir)) = hit.ball {
                let (p, n) = (game.world.balls[i].pos.as_vec2(), dir.as_vec2());
                for k in 0..14 {
                    dot(f, table, p + n * (r * 1.3 + k as f32 * 0.0075), 0.0032);
                }
            }
        }
        let tip = from - d * (r + 0.012 + aim.pull as f32 * 0.13);
        let axis = vec3(-d.x, 0.13, -d.y).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Y, axis);
        let base = vec3(tip.x, r + ground(table, game.world.balls[0].pos).0 as f32, tip.y);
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
        let now: Vec<_> = world.balls.iter().enumerate().map(|(i, b)| (center(world, i), b.on_table)).collect();
        if self.last.len() == now.len() {
            for (i, (a, b)) in self.last.iter().zip(&now).enumerate() {
                if a.1 && !b.1 {
                    self.falling.push((i, 0.0, a.0, vec2(b.0.x, b.0.z)));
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
/// Altura y pendiente como se dibujan: exageradas para que se noten.
/// La física usa las reales; aquí todo lo que se apoya en el paño sube igual.
fn ground(table: &Table, p: DVec2) -> (f64, DVec2) {
    let (y, slope) = table.ground(p);
    (y * TALL, slope * TALL)
}
/// Normal del paño a partir de su pendiente.
fn normal(slope: DVec2) -> Vec3 {
    vec3(-slope.x as f32, 1.0, -slope.y as f32).normalize()
}
/// Marca plana apoyada en el paño, inclinada como él.
fn decal(f: &mut Frame, table: &Table, mesh: Mesh, c: Vec2, r: f32, color: Vec4) {
    let (y, slope) = ground(table, c.as_dvec2());
    let n = normal(slope);
    let at = vec3(c.x, y as f32, c.y) + n * 0.003;
    let turn = Quat::from_rotation_arc(Vec3::Y, n);
    f.add(mesh, Material::Unlit, color, Mat4::from_scale_rotation_translation(vec3(r, 0.0005, r), turn, at));
}
fn ring(f: &mut Frame, table: &Table, c: Vec2, r: f32, color: Vec4) {
    decal(f, table, Mesh::Ring, c, r, color);
}
fn dot(f: &mut Frame, table: &Table, c: Vec2, r: f32) {
    decal(f, table, Mesh::Cylinder, c, r, rgb(WHITE));
}
/// Centro de una bola en pantalla.
fn center(world: &World, i: usize) -> Vec3 {
    let p = world.balls[i].pos;
    vec3(p.x as f32, (R + world.height(i) * TALL) as f32, p.y as f32)
}
fn ball(f: &mut Frame, i: usize, c: Vec3, rot: Quat) {
    let model = Mat4::from_scale_rotation_translation(Vec3::splat(R as f32), rot, c);
    f.add(Mesh::Sphere, Material::Ball(i as u32), rgb(BALLS[i % 10]), model);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_camara_ve_toda_la_mesa_desde_cualquier_lado() {
        let size = DVec2::new(1.0, 1.8);
        for aspect in [0.45, 0.6, 0.8, 1.6] {
            for pitch in [0.4, 0.8, 1.05, FRAC_PI_2] {
                for k in 0..12 {
                    let pose = Pose { yaw: k as f32 * 0.55, pitch, zoom: 1.0 };
                    let cam = Camera::new(size, aspect, pose, Vec2::ZERO);
                    let mut reach = 0.0f32;
                    for (x, y) in [(-0.1, -0.1), (1.1, -0.1), (-0.1, 1.9), (1.1, 1.9)] {
                        let s = cam.view_proj.project_point3(vec3(x, 0.0, y));
                        assert!(s.x.abs() <= 1.0 && s.y.abs() <= 1.0, "{aspect} {pose:?} {s}");
                        reach = reach.max(s.x.abs()).max(s.y.abs());
                    }
                    assert!(reach > 0.85, "{aspect} {pose:?} {reach}");
                }
            }
        }
    }

    #[test]
    fn el_taco_sigue_al_dedo() {
        let (size, at) = (DVec2::new(1.0, 1.8), DVec2::new(0.4, 1.3));
        for pose in [TILT, TOP, Pose { yaw: 2.0, pitch: 0.5, zoom: 2.0 }] {
            let cam = Camera::new(size, 0.6, pose, at.as_vec2());
            let px = |p: DVec2| {
                let q = cam.view_proj.project_point3(vec3(p.x as f32, 0.0, p.y as f32));
                vec2(q.x * 0.6, -q.y)
            };
            for k in 0..8 {
                let drag = Vec2::from_angle(k as f32 * 0.8);
                let dir = cam.drag(at, drag.x, drag.y);
                let seen = (px(at + dir * 0.02) - px(at)).normalize();
                assert!(seen.dot(drag) > 0.999, "{pose:?} {drag} {seen}");
            }
        }
    }

    #[test]
    fn detras_de_la_blanca_la_bola_queda_enfrente() {
        for l in 0..game::LEVELS.len() {
            let game = Game::new(l);
            let mut rig = Rig::default();
            rig.set(Preset::Cue, &game);
            let cam = rig.update(&game, 0.6, 10.0);
            let see = |i: usize| {
                let p = game.world.balls[i].pos.as_vec2();
                cam.view_proj.project_point3(vec3(p.x, 0.03, p.y))
            };
            let (cue, ball) = (see(0), see(1));
            assert!(cue.truncate().abs().max_element() < 0.95, "nivel {} {cue}", l + 1);
            assert!(ball.truncate().abs().max_element() < 0.95, "nivel {} {ball}", l + 1);
            assert!(ball.y > cue.y, "nivel {}", l + 1);
        }
    }
}
