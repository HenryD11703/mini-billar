//! Físicas de billar. Unidades SI: metros, segundos, radianes.
//! El plano de la mesa es XY; Z apunta hacia arriba.
use glam::{DQuat, DVec2, DVec3, dvec2};

pub const R: f64 = 0.028575;
pub const G: f64 = 9.81;
pub const DT: f64 = 1.0 / 240.0;
/// Las alturas se dibujan este tanto más altas para que se noten. Los choques de una
/// bola en el aire usan lo dibujado, para que lo que se ve sea lo que choca.
pub const TALL: f64 = 1.9;
/// Altura que una bola debe librar para pasar por encima.
pub const WALL_TOP: f64 = 0.024;
pub const POST_TOP: f64 = 0.035;
pub const MOVER_TOP: f64 = 0.045;
/// Escalón que una bola sube sin chocar.
const STEP: f64 = 0.004;
/// Choques que se resuelven como máximo en un paso.
const MAX_HITS: usize = 128;
/// Un acercamiento más lento (m/s) es ruido de redondeo, no un choque.
const NUDGE: f64 = 1e-9;
const LAND_E: f64 = 0.35;
const BALL_E: f64 = 0.95;
const BALL_MU: f64 = 0.06;
const WALL_E: f64 = 0.8;
const WALL_MU: f64 = 0.2;
const REST: f64 = 0.004;
/// El hielo no acelera más allá de esta velocidad (m/s).
const BOOST_CAP: f64 = 3.5;
/// Velocidad total que el hielo le puede dar a una bola en un mismo tiro (m/s).
const BOOST_PER_SHOT: f64 = 1.6;
/// Una bola que en este tiempo no avanza ni un milímetro queda quieta.
const STILL_STEPS: u32 = 60;

#[derive(Clone, Copy, Debug)]
pub struct Surface {
    /// Fricción mientras la bola desliza.
    pub slide: f64,
    /// Resistencia mientras rueda.
    pub roll: f64,
    /// Qué tan rápido la bola toma la velocidad de la corriente (1/s).
    pub drag: f64,
    /// Velocidad de la corriente (m/s).
    pub flow: DVec2,
    /// Aceleración del viento (m/s²).
    pub push: DVec2,
    /// Segundos entre ráfagas; 0 es viento constante.
    pub gust: f64,
    /// Aceleración hacia donde ya va la bola (m/s²).
    pub boost: f64,
    /// Cuánto gira el rumbo por metro recorrido (rad/m).
    pub curl: f64,
}

impl Surface {
    /// Fuerza del viento en el instante `t`, de 0 a 1.
    pub fn gust_at(&self, t: f64) -> f64 {
        if self.gust == 0.0 {
            return 1.0;
        }
        // Sopla algo más de la mitad del ciclo y luego hay calma.
        ((t / self.gust * std::f64::consts::TAU).sin() * 1.6 + 0.5).clamp(0.0, 1.0)
    }
}

pub const CLOTH: Surface = Surface {
    slide: 0.2,
    // Un paño de torneo ronda 0.01. Aquí es más alto para que los tiros terminen pronto.
    roll: 0.04,
    drag: 0.0,
    flow: DVec2::ZERO,
    push: DVec2::ZERO,
    gust: 0.0,
    boost: 0.0,
    curl: 0.0,
};

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Rect { min: DVec2, max: DVec2 },
    Ellipse { center: DVec2, radii: DVec2 },
}

impl Shape {
    pub fn contains(&self, p: DVec2) -> bool {
        match *self {
            Shape::Rect { min, max } => p.cmpge(min).all() && p.cmple(max).all(),
            Shape::Ellipse { center, radii } => ((p - center) / radii).length_squared() <= 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub shape: Shape,
    pub surface: Surface,
}

#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub a: DVec2,
    pub b: DVec2,
    /// Altura en cada extremo.
    pub top: [f64; 2],
    /// Costado de una rampa: solo choca desde afuera, el lado de `(b - a).perp()`.
    pub face: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Circle {
    pub c: DVec2,
    pub r: f64,
}

/// Desnivel del paño. Todos bajan a cero en su orilla sin escalón.
#[derive(Clone, Copy, Debug)]
pub enum Relief {
    /// Loma, u hoyo si `h` es negativa.
    Bump { c: DVec2, radii: DVec2, h: f64 },
    /// Parte alta plana con rampas de ancho `ramp` alrededor.
    Mesa { min: DVec2, max: DVec2, ramp: f64, h: f64 },
    /// Rampa de salto: sube de `a` a `b` y ahí se corta.
    Ramp { a: DVec2, b: DVec2, half: f64, h: f64 },
}

impl Relief {
    /// Altura y pendiente en un punto.
    pub fn at(&self, p: DVec2) -> (f64, DVec2) {
        match *self {
            Relief::Bump { c, radii, h } => {
                let d = (p - c) / radii;
                let k = 1.0 - d.length_squared();
                if k <= 0.0 { (0.0, DVec2::ZERO) } else { (h * k * k, d / radii * (-4.0 * h * k)) }
            }
            Relief::Mesa { min, max, ramp, h } => {
                // Subida suave desde cada lado y su derivada.
                let side = |x: f64, a: f64, b: f64| {
                    let (d, s) = if x - a < b - x { (x - a, 1.0) } else { (b - x, -1.0) };
                    let t = (d / ramp).clamp(0.0, 1.0);
                    (t * t * (3.0 - 2.0 * t), s * 6.0 * t * (1.0 - t) / ramp)
                };
                let (x, dx) = side(p.x, min.x, max.x);
                let (y, dy) = side(p.y, min.y, max.y);
                (h * x * y, dvec2(dx * y, x * dy) * h)
            }
            Relief::Ramp { a, b, half, h } => {
                let len = a.distance(b);
                let d = (b - a) / len;
                let (t, s) = ((p - a).dot(d) / len, (p - a).perp_dot(d));
                if (0.0..=1.0).contains(&t) && s.abs() <= half {
                    (h * t, d * h / len)
                } else {
                    (0.0, DVec2::ZERO)
                }
            }
        }
    }
}

/// Poste que se mueve solo, como el molino del minigolf.
#[derive(Clone, Copy, Debug)]
pub enum Path {
    /// Gira alrededor de `c`; `speed` en radianes por segundo.
    Orbit { c: DVec2, r: f64, speed: f64, phase: f64 },
    /// Va y viene entre dos puntos cada `period` segundos.
    Slide { a: DVec2, b: DVec2, period: f64 },
}

#[derive(Clone, Copy, Debug)]
pub struct Mover {
    pub path: Path,
    pub r: f64,
}

impl Mover {
    pub fn at(&self, t: f64) -> DVec2 {
        match self.path {
            Path::Orbit { c, r, speed, phase } => c + DVec2::from_angle(phase + speed * t) * r,
            Path::Slide { a, b, period } => {
                a.lerp(b, 0.5 - 0.5 * (t / period * std::f64::consts::TAU).cos())
            }
        }
    }
    /// Si una bola en `p` estorba en algún punto del recorrido.
    pub fn sweeps(&self, p: DVec2) -> bool {
        let d = match self.path {
            Path::Orbit { c, r, .. } => (p.distance(c) - r).abs(),
            Path::Slide { a, b, .. } => {
                let ab = b - a;
                p.distance(a + ab * ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0))
            }
        };
        d < self.r + R
    }
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub reliefs: Vec<Relief>,
    /// Huecos sin fondo: esquina mínima y máxima.
    pub pits: Vec<[DVec2; 2]>,
    pub movers: Vec<Mover>,
    pub size: DVec2,
    pub walls: Vec<Wall>,
    pub posts: Vec<Circle>,
    pub pockets: Vec<Circle>,
    pub zones: Vec<Zone>,
}

impl Table {
    /// Agrega una rampa de salto con sus costados.
    pub fn add_ramp(&mut self, a: DVec2, b: DVec2, half: f64, h: f64) {
        let side = (b - a).normalize().perp() * half;
        self.reliefs.push(Relief::Ramp { a, b, half, h });
        let mut face = |p: DVec2, q: DVec2, top: [f64; 2]| {
            let outside = (p + q) / 2.0 - (a + b) / 2.0;
            if (q - p).perp().dot(outside) > 0.0 {
                self.walls.push(Wall { a: p, b: q, top, face: true });
            } else {
                self.walls.push(Wall { a: q, b: p, top: [top[1], top[0]], face: true });
            }
        };
        face(a + side, b + side, [0.0, h]);
        face(a - side, b - side, [0.0, h]);
        face(b - side, b + side, [h, h]);
    }

    pub fn in_pit(&self, p: DVec2) -> bool {
        self.pits.iter().any(|q| p.cmpge(q[0]).all() && p.cmple(q[1]).all())
    }

    /// Altura y pendiente del paño en un punto.
    pub fn ground(&self, p: DVec2) -> (f64, DVec2) {
        self.reliefs.iter().map(|r| r.at(p)).fold((0.0, DVec2::ZERO), |a, b| (a.0 + b.0, a.1 + b.1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub pos: DVec2,
    pub vel: DVec2,
    pub spin: DVec3,
    pub on_table: bool,
    /// Orientación, solo para dibujarla rodando.
    pub rot: DQuat,
    /// En el aire después de una rampa.
    pub air: bool,
    /// Altura y velocidad vertical; solo valen en el aire.
    pub z: f64,
    pub vz: f64,
    anchor: DVec2,
    still: u32,
    boosted: f64,
    tangled: bool,
}

impl Ball {
    pub fn at(pos: DVec2) -> Self {
        Ball { pos, vel: DVec2::ZERO, spin: DVec3::ZERO, on_table: true, rot: DQuat::IDENTITY, air: false, z: 0.0, vz: 0.0, anchor: pos, still: 0, boosted: 0.0, tangled: false }
    }
    /// Velocidad del punto que toca el paño.
    pub fn slip(&self) -> DVec2 {
        self.vel + dvec2(-self.spin.y, self.spin.x) * R
    }
    pub fn moving(&self) -> bool {
        self.on_table && (self.air || self.vel != DVec2::ZERO || self.spin != DVec3::ZERO)
    }
    fn stop(&mut self) {
        self.vel = DVec2::ZERO;
        self.spin = DVec3::ZERO;
        self.air = false;
        self.vz = 0.0;
    }
    /// Impulso horizontal (por unidad de masa) en el punto que toca el paño.
    fn floor_impulse(&mut self, j: DVec2) {
        self.vel += j;
        let k = 2.5 / R;
        self.spin.x += k * j.y;
        self.spin.y -= k * j.x;
    }
    fn set_rolling(&mut self) {
        self.spin.x = -self.vel.y / R;
        self.spin.y = self.vel.x / R;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Balls { a: usize, b: usize, speed: f64 },
    Cushion { ball: usize, speed: f64 },
    Pocketed { ball: usize, pocket: usize },
    /// Cayó en un hueco.
    Fell { ball: usize },
    Landed { ball: usize, speed: f64 },
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub table: Table,
    pub balls: Vec<Ball>,
    /// Reloj de la mesa: mueve los postes y las ráfagas.
    pub time: f64,
}

/// Recorrido que tendría un tiro, para la guía.
#[derive(Clone, Debug, Default)]
pub struct Preview {
    /// Un punto por paso; z es la altura real.
    pub path: Vec<DVec3>,
    /// Termina en un hueco.
    pub lost: bool,
    /// Lo primero que toca. `None` si se detiene, cae o la guía se corta antes.
    pub hit: Option<Touch>,
    /// La guía se cortó: el tiro sigue, pero ya no se muestra.
    pub cut: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Touch {
    /// Centro de la bola al tocar.
    pub at: DVec2,
    /// Bola tocada y hacia dónde sale.
    pub ball: Option<(usize, DVec2)>,
}

/// Poste, su velocidad y su altura.
type Obstacle = (Circle, DVec2, f64);

#[derive(Clone, Copy)]
enum Hit {
    /// Con la altura de la segunda respecto a la primera.
    Balls(usize, usize, f64),
    /// Bola contra algo fijo; normal hacia la bola y velocidad de lo fijo.
    Fixed(usize, DVec2, DVec2),
}

/// Tiempo hasta que un punto que se mueve llega a distancia `r` del origen.
fn toi(d: DVec2, v: DVec2, r: f64) -> Option<f64> {
    let b = d.dot(v);
    if b >= -NUDGE * r {
        return None;
    }
    let c = d.length_squared() - r * r;
    if c <= 0.0 {
        return Some(0.0);
    }
    let a = v.length_squared();
    let disc = b * b - a * c;
    (disc >= 0.0).then(|| (-b - disc.sqrt()) / a)
}

impl World {
    pub fn moving(&self) -> bool {
        self.balls.iter().any(Ball::moving)
    }

    pub fn surface_at(&self, p: DVec2) -> Surface {
        self.table.zones.iter().rev().find(|z| z.shape.contains(p)).map_or(CLOTH, |z| z.surface)
    }

    /// Altura real de una bola.
    pub fn height(&self, i: usize) -> f64 {
        let b = &self.balls[i];
        if b.air { b.z } else { self.table.ground(b.pos).0 }
    }

    /// Tiro. `side` y `top` son el punto de golpe, de -1 a 1.
    pub fn shoot(&mut self, i: usize, dir: DVec2, speed: f64, side: f64, top: f64) {
        let d = dir.normalize_or_zero();
        let off = dvec2(side, top).clamp_length_max(1.0) * 0.5;
        let w = 2.5 * speed / R;
        for b in &mut self.balls {
            b.boosted = 0.0;
        }
        let b = &mut self.balls[i];
        b.vel = d * speed;
        b.spin = DVec3::new(-d.y * off.y * w, d.x * off.y * w, -off.x * w);
    }

    /// Simula un tiro hasta el primer choque. Si el tiro se curva, la guía termina
    /// `curve` metros después de que empieza a desviarse.
    pub fn preview(&self, i: usize, dir: DVec2, speed: f64, side: f64, top: f64, curve: f64) -> Preview {
        let mut w = self.clone();
        let (from, d) = (self.balls[i].pos, dir.normalize_or_zero());
        w.shoot(i, dir, speed, side, top);
        let mut out = Preview { path: vec![from.extend(self.height(i))], ..Default::default() };
        let (mut events, mut bent, mut far) = (vec![], 0.0, 0.0f64);
        for _ in 0..240 * 8 {
            let before = w.balls[i].pos;
            w.step(&mut events);
            let b = w.balls[i];
            events.retain(|e| !matches!(e, Event::Landed { .. }));
            let here = b.pos.extend(w.height(i));
            match events.first() {
                Some(Event::Balls { a, b: j, .. }) => {
                    let other = if *a == i { *j } else { *a };
                    let out_dir = w.balls[other].vel.normalize_or(d);
                    let at = self.balls[other].pos - out_dir * 2.0 * R;
                    out.path.push(at.extend(here.z));
                    out.hit = Some(Touch { at, ball: Some((other, out_dir)) });
                    break;
                }
                Some(Event::Cushion { .. }) => {
                    out.path.push(here);
                    out.hit = Some(Touch { at: b.pos, ball: None });
                    break;
                }
                Some(e) => {
                    out.path.push(here);
                    out.lost = matches!(e, Event::Fell { .. });
                    break;
                }
                None => {}
            }
            out.path.push(here);
            let ahead = (b.pos - from).dot(d);
            if bent > 0.0 || (b.pos - from).perp_dot(d).abs() > 0.004 || ahead < far - 0.002 {
                bent += b.pos.distance(before);
            }
            far = far.max(ahead);
            if bent > curve {
                out.cut = true;
                break;
            }
            if !b.moving() {
                break;
            }
        }
        out
    }

    /// Avanza un paso fijo `DT`.
    pub fn step(&mut self, events: &mut Vec<Event>) {
        let before: Vec<_> =
            self.balls.iter().map(|b| (b.pos, self.table.ground(b.pos))).collect();
        for i in 0..self.balls.len() {
            if self.balls[i].air {
                // En el aire solo empuja el viento.
                let s = self.surface_at(self.balls[i].pos);
                let gust = s.gust_at(self.time);
                self.balls[i].vel += s.push * gust * DT;
            } else if self.balls[i].moving() {
                let s = self.surface_at(self.balls[i].pos);
                let slope = self.table.ground(self.balls[i].pos).1;
                forces(&mut self.balls[i], s, s.gust_at(self.time), slope);
            }
        }
        // Dentro del paso cada poste va en línea recta a velocidad constante.
        let mut posts: Vec<Obstacle> =
            self.table.posts.iter().map(|c| (*c, DVec2::ZERO, POST_TOP)).collect();
        for m in &self.table.movers {
            let c = m.at(self.time);
            posts.push((Circle { c, r: m.r }, (m.at(self.time + DT) - c) / DT, MOVER_TOP));
        }
        let mut left = DT;
        // Un montón de bolas apretadas puede chocar sin fin dentro de un mismo paso.
        // Tras varios choques dejan de rebotar y, si ni así acaban, pierden velocidad:
        // esperan al siguiente paso sin atravesar nada ni acumular fuerza.
        let mut tangled = true;
        for k in 0..MAX_HITS {
            let next = self.next_hit(left, &posts);
            let t = next.map_or(left, |n| n.0);
            self.advance(t, events);
            for (c, v, _) in &mut posts {
                c.c += *v * t;
            }
            left -= t;
            let Some((_, hit)) = next else {
                tangled = false;
                break;
            };
            self.resolve(hit, k > MAX_HITS / 4, events);
            if k > MAX_HITS * 3 / 4 {
                let (a, b) = match hit {
                    Hit::Balls(a, b, _) => (a, b),
                    Hit::Fixed(a, ..) => (a, a),
                };
                self.balls[a].tangled = true;
                self.balls[b].tangled = true;
            }
        }
        for b in &mut self.balls {
            if tangled && b.tangled {
                b.vel *= 0.5;
                b.spin *= 0.5;
            }
            b.tangled = false;
        }
        self.fly(&before, events);
        self.unstick(events);
        self.time += DT;
        for b in self.balls.iter_mut().filter(|b| b.moving()) {
            b.rot = (DQuat::from_scaled_axis(b.spin * DT) * b.rot).normalize();
            if b.air || b.pos.distance_squared(b.anchor) > 1e-6 {
                b.anchor = b.pos;
                b.still = 0;
            } else {
                b.still = (b.still + 1).min(STILL_STEPS);
                // La cuenta no se reinicia al parar: así dos bolas apoyadas en un hoyo
                // no se despiertan una a la otra sin fin.
                if b.still == STILL_STEPS && b.vel.length() < 0.05 {
                    b.stop();
                }
            }
        }
    }

    /// Despegue, vuelo, aterrizaje y caída en huecos.
    fn fly(&mut self, before: &[(DVec2, (f64, DVec2))], events: &mut Vec<Event>) {
        for (i, (from, (g0, slope))) in before.iter().enumerate() {
            let b = &mut self.balls[i];
            if !b.on_table {
                continue;
            }
            let (ground, now) = self.table.ground(b.pos);
            if !b.air {
                let z = g0 + slope.dot(b.pos - from);
                // Solo despega donde el suelo se corta; en lomas suaves sigue pegada.
                if z - ground > 0.003 {
                    (b.air, b.z, b.vz) = (true, z, slope.dot(b.vel));
                }
            }
            if b.air {
                b.vz -= G * DT;
                b.z += b.vz * DT;
                if b.z > ground {
                    continue;
                }
            }
            if self.table.in_pit(b.pos) {
                b.stop();
                b.on_table = false;
                events.push(Event::Fell { ball: i });
            } else if b.air {
                let hit = (now.dot(b.vel) - b.vz).max(0.0);
                let grip = 0.2 * (1.0 + LAND_E) * hit;
                let u = b.slip();
                b.floor_impulse((-u * 2.0 / 7.0).clamp_length_max(grip));
                b.z = ground;
                if hit > 0.5 {
                    b.vz = now.dot(b.vel) + LAND_E * hit;
                } else {
                    (b.air, b.vz) = (false, 0.0);
                }
                events.push(Event::Landed { ball: i, speed: hit });
            }
        }
    }

    /// Una bola que cae encima de otra puede quedar encimada: choca y se separan.
    fn unstick(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.balls.len() {
            for j in i + 1..self.balls.len() {
                if !self.balls[i].on_table || !self.balls[j].on_table {
                    continue;
                }
                let dz = self.lift(i, j);
                let reach = (4.0 * R * R - dz * dz).max(0.0).sqrt();
                let d = self.balls[j].pos - self.balls[i].pos;
                let over = reach - d.length();
                if over > 1e-5 {
                    let n = d.normalize_or(DVec2::X);
                    self.resolve(Hit::Balls(i, j, dz), false, events);
                    self.balls[i].pos -= n * over * 0.5;
                    self.balls[j].pos += n * over * 0.5;
                }
            }
        }
    }

    /// Altura dibujada de `j` respecto a `i`. Entre bolas apoyadas se toma como cero.
    fn lift(&self, i: usize, j: usize) -> f64 {
        if self.balls[i].air || self.balls[j].air {
            (self.height(j) - self.height(i)) * TALL
        } else {
            0.0
        }
    }

    fn advance(&mut self, t: f64, events: &mut Vec<Event>) {
        for (i, b) in self.balls.iter_mut().enumerate() {
            if !b.on_table || b.vel == DVec2::ZERO {
                continue;
            }
            let from = b.pos;
            b.pos += b.vel * t;
            let seg = b.pos - from;
            let l2 = seg.length_squared();
            // Volando pasa sobre la tronera, salvo que ya vaya saliendo de la mesa.
            let size = self.table.size;
            let inside = b.pos.cmpgt(DVec2::ZERO).all() && b.pos.cmplt(size).all();
            if b.air && b.z > 0.02 && inside {
                continue;
            }
            for (k, p) in self.table.pockets.iter().enumerate() {
                let u = if l2 > 0.0 { ((p.c - from).dot(seg) / l2).clamp(0.0, 1.0) } else { 0.0 };
                if (from + seg * u).distance_squared(p.c) < p.r * p.r {
                    b.on_table = false;
                    b.pos = p.c;
                    b.stop();
                    events.push(Event::Pocketed { ball: i, pocket: k });
                    break;
                }
            }
        }
    }

    fn fixed_hit(&self, p: DVec2, v: DVec2, z: f64, posts: &[Obstacle]) -> Option<(f64, DVec2, DVec2)> {
        let mut best: Option<(f64, DVec2, DVec2)> = None;
        let mut add = |t: f64, n: DVec2, by: DVec2| {
            if best.is_none_or(|b| t < b.0) {
                best = Some((t, n, by));
            }
        };
        for w in &self.table.walls {
            let ab = w.b - w.a;
            let mut n = ab.perp().normalize();
            let mut dist = (p - w.a).dot(n);
            if dist < 0.0 {
                if w.face {
                    continue;
                }
                n = -n;
                dist = -dist;
            }
            let vn = v.dot(n);
            if vn < -NUDGE {
                let t = ((dist - R) / -vn).max(0.0);
                let u = (p + v * t - w.a).dot(ab) / ab.length_squared();
                let top = w.top[0] + (w.top[1] - w.top[0]) * u.clamp(0.0, 1.0);
                if (0.0..=1.0).contains(&u) && z + STEP < top {
                    add(t, n, DVec2::ZERO);
                }
            }
            for (e, top) in [(w.a, w.top[0]), (w.b, w.top[1])] {
                if z + STEP < top
                    && let Some(t) = toi(p - e, v, R) {
                    add(t, (p + v * t - e).normalize(), DVec2::ZERO);
                }
            }
        }
        for (c, u, top) in posts {
            if z >= *top {
                continue;
            }
            let rel = v - *u;
            if let Some(t) = toi(p - c.c, rel, R + c.r) {
                add(t, (p + rel * t - c.c).normalize(), *u);
            }
        }
        best
    }

    fn next_hit(&self, max: f64, posts: &[Obstacle]) -> Option<(f64, Hit)> {
        let mut best: Option<(f64, Hit)> = None;
        let mut add = |t: f64, h: Hit| {
            if t <= max && best.is_none_or(|b| t < b.0) {
                best = Some((t, h));
            }
        };
        for (i, a) in self.balls.iter().enumerate().filter(|(_, b)| b.on_table) {
            if let Some((t, n, by)) = self.fixed_hit(a.pos, a.vel, self.height(i), posts) {
                add(t, Hit::Fixed(i, n, by));
            }
            for (j, b) in self.balls.iter().enumerate().skip(i + 1).filter(|(_, b)| b.on_table) {
                let dz = self.lift(i, j);
                if dz.abs() < 2.0 * R
                    && let Some(t) = toi(b.pos - a.pos, b.vel - a.vel, (4.0 * R * R - dz * dz).sqrt())
                {
                    add(t, Hit::Balls(i, j, dz));
                }
            }
        }
        best
    }

    /// `soft`: sin rebote.
    fn resolve(&mut self, hit: Hit, soft: bool, events: &mut Vec<Event>) {
        match hit {
            Hit::Balls(i, j, dz) => {
                let (mut a, mut b) = (self.balls[i], self.balls[j]);
                let n = (b.pos - a.pos).normalize_or(DVec2::X);
                // Parte horizontal y vertical de la línea entre centros.
                let up = (dz / (2.0 * R)).clamp(-1.0, 1.0);
                let flat = (1.0 - up * up).sqrt();
                let t = n.perp();
                let rel = a.vel - b.vel;
                let vn = (rel.dot(n) * flat + (a.vz - b.vz) * TALL * up).max(0.0);
                let e = if soft || vn < 0.02 { 0.0 } else { BALL_E };
                let jn = 0.5 * (1.0 + e) * vn;
                let s = rel.dot(t) + R * (a.spin.z + b.spin.z);
                let jt = (-s / 7.0).clamp(-BALL_MU * jn, BALL_MU * jn);
                a.vel += t * jt - n * jn * flat;
                b.vel += n * jn * flat - t * jt;
                if a.air {
                    a.vz -= jn * up / TALL;
                }
                if b.air {
                    b.vz += jn * up / TALL;
                }
                a.spin.z += 2.5 / R * jt;
                b.spin.z += 2.5 / R * jt;
                self.balls[i] = a;
                self.balls[j] = b;
                events.push(Event::Balls { a: i, b: j, speed: vn });
            }
            Hit::Fixed(i, n, by) => {
                let b = &mut self.balls[i];
                b.vel -= by;
                let vn = (-b.vel.dot(n)).max(0.0);
                let e = if soft || vn < 0.02 { 0.0 } else { WALL_E };
                let jn = (1.0 + e) * vn;
                let t = n.perp();
                let s = b.vel.dot(t) - R * b.spin.z;
                let jt = (-s * 2.0 / 7.0).clamp(-WALL_MU * jn, WALL_MU * jn);
                b.vel += n * jn + t * jt;
                b.spin.z -= 2.5 / R * jt;
                b.vel += by;
                // La banda real toca por encima del centro y frena el giro de rodado.
                // Se aproxima acercando el giro al de rodar con la nueva velocidad.
                let flat = b.spin;
                b.set_rolling();
                b.spin.x = flat.x + (b.spin.x - flat.x) * 0.75;
                b.spin.y = flat.y + (b.spin.y - flat.y) * 0.75;
                events.push(Event::Cushion { ball: i, speed: vn });
            }
        }
    }

    /// Punto donde se detendría en línea recta una bola: para la guía de tiro.
    /// Devuelve la distancia y, si es una bola, su índice.
    pub fn ray(&self, i: usize, dir: DVec2) -> (f64, Option<usize>) {
        let p = self.balls[i].pos;
        let d = dir.normalize_or_zero();
        let mut posts: Vec<_> = self.table.posts.iter().map(|c| (*c, DVec2::ZERO, POST_TOP)).collect();
        for m in &self.table.movers {
            posts.push((Circle { c: m.at(self.time), r: m.r }, DVec2::ZERO, MOVER_TOP));
        }
        let mut best = (self.fixed_hit(p, d, self.height(i), &posts).map_or(9.0, |h| h.0), None);
        for (j, b) in self.balls.iter().enumerate() {
            if j != i
                && b.on_table
                && let Some(t) = toi(p - b.pos, d, 2.0 * R)
                && t < best.0
            {
                best = (t, Some(j));
            }
        }
        best
    }
}

fn forces(b: &mut Ball, s: Surface, gust: f64, slope: DVec2) {
    // La bola siempre va pegada al paño: la pendiente solo la empuja cuesta abajo.
    b.vel -= slope * G * DT;
    let v = b.vel.length();
    // El viento se apaga en bolas casi quietas para que la mesa pueda detenerse.
    b.vel += s.push * gust * (v / 0.3).min(1.0) * DT;
    if s.boost > 0.0 && v > 0.05 && v < BOOST_CAP && b.boosted < BOOST_PER_SHOT {
        b.boosted += s.boost * DT;
        b.vel += b.vel / v * s.boost * DT;
    }
    if s.curl != 0.0 {
        // Gira rumbo y rodado juntos: el trazo depende del camino, no de la fuerza.
        let turn = DVec2::from_angle(s.curl * v * DT);
        b.vel = turn.rotate(b.vel);
        let w = turn.rotate(b.spin.truncate());
        b.spin = w.extend(b.spin.z);
    }
    b.vel = s.flow + (b.vel - s.flow) * (-s.drag * DT).exp();

    let u = b.slip();
    let speed = u.length();
    let limit = 3.5 * s.slide * G * DT;
    if speed > limit {
        b.floor_impulse(-u / speed * s.slide * G * DT);
    } else {
        b.floor_impulse(-u * 2.0 / 7.0);
        let v = b.vel.length();
        let slow = (v - s.roll * G * DT).max(0.0);
        if slow >= REST {
            b.vel *= slow / v;
        } else if slope.length() * 5.0 / 7.0 < s.roll {
            b.stop();
            return;
        }
        b.set_rolling();
    }
    // El efecto lateral pivotea sobre el paño y se pierde solo.
    let dz = 50.0 * s.slide * DT;
    b.spin.z -= b.spin.z.clamp(-dz, dz);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut World) -> Vec<Event> {
        let mut ev = vec![];
        for _ in 0..240 * 120 {
            if !w.moving() {
                return ev;
            }
            w.step(&mut ev);
        }
        panic!("la mesa no se detuvo");
    }
    fn open(balls: &[DVec2]) -> World {
        World { table: Table::default(), balls: balls.iter().map(|p| Ball::at(*p)).collect(), time: 0.0 }
    }
    fn with(surface: Surface) -> World {
        let mut w = open(&[DVec2::ZERO]);
        let (min, max) = (dvec2(-50.0, -50.0), dvec2(50.0, 50.0));
        w.table.zones.push(Zone { shape: Shape::Rect { min, max }, surface });
        w
    }

    #[test]
    fn rueda_a_cinco_septimos() {
        let mut w = open(&[DVec2::ZERO]);
        w.shoot(0, DVec2::X, 3.0, 0.0, 0.0);
        let mut ev = vec![];
        while w.balls[0].slip().length() > 1e-9 {
            w.step(&mut ev);
        }
        assert!((w.balls[0].vel.x - 3.0 * 5.0 / 7.0).abs() < 0.01, "{}", w.balls[0].vel.x);
    }

    #[test]
    fn distancia_de_frenado() {
        let mut w = open(&[DVec2::ZERO]);
        w.balls[0].vel = DVec2::X;
        w.balls[0].set_rolling();
        run(&mut w);
        let esperado = 1.0 / (2.0 * CLOTH.roll * G);
        assert!((w.balls[0].pos.x / esperado - 1.0).abs() < 0.01);
    }

    #[test]
    fn choque_a_noventa_grados() {
        let mut w = open(&[DVec2::ZERO, dvec2(0.1, R)]);
        w.shoot(0, DVec2::X, 4.0, 0.0, 0.0);
        let mut ev = vec![];
        while ev.is_empty() {
            w.step(&mut ev);
        }
        let ang = w.balls[0].vel.angle_to(w.balls[1].vel).to_degrees().abs();
        // Ideal: 90°. El rebote de 0.95 quita ~2.6° y la fricción entre bolas ~3.4°.
        assert!((83.0..90.0).contains(&ang), "{ang}");
        let p = w.balls[0].vel + w.balls[1].vel;
        assert!(p.y.abs() < 1e-9 && p.x > 3.5 && p.x <= 4.0, "{p}");
    }

    #[test]
    fn retroceso_y_corrido() {
        let end = |top| {
            let mut w = open(&[DVec2::ZERO, dvec2(0.3, 0.0)]);
            w.shoot(0, DVec2::X, 3.0, 0.0, top);
            run(&mut w);
            w.balls[0].pos.x
        };
        assert!(end(-1.0) < 0.1);
        assert!(end(1.0) > 0.4);
    }

    #[test]
    fn cada_superficie_cambia_el_tiro() {
        let dist = |s| {
            let mut w = with(s);
            w.shoot(0, DVec2::X, 2.0, 0.0, 0.0);
            run(&mut w);
            w.balls[0].pos
        };
        let cloth = dist(CLOTH).x;
        assert!(dist(Surface { roll: 0.2, ..CLOTH }).x < cloth * 0.4);
        assert!(dist(Surface { drag: 1.5, ..CLOTH }).x < cloth * 0.6);
    }

    #[test]
    fn el_hielo_acelera_hasta_un_limite() {
        let mut w = with(Surface { slide: 0.012, roll: 0.0, boost: 1.5, ..CLOTH });
        w.shoot(0, DVec2::X, 1.0, 0.0, 0.0);
        let mut ev = vec![];
        for _ in 0..240 {
            w.step(&mut ev);
        }
        assert!(w.balls[0].vel.x > 1.8, "{}", w.balls[0].vel);
        for _ in 0..240 * 20 {
            w.step(&mut ev);
        }
        assert!(w.balls[0].vel.x < BOOST_CAP + 0.1);
    }

    #[test]
    fn el_aceite_curva_igual_a_cualquier_fuerza() {
        let heading = |speed| {
            let mut w = with(Surface { slide: 0.03, curl: 2.0, ..CLOTH });
            w.shoot(0, DVec2::X, speed, 0.0, 0.0);
            let (mut ev, mut path) = (vec![], 0.0);
            while path < 0.4 {
                let p = w.balls[0].pos;
                w.step(&mut ev);
                path += p.distance(w.balls[0].pos);
            }
            w.balls[0].vel.to_angle()
        };
        assert!((heading(1.5) - 0.8).abs() < 0.05, "{}", heading(1.5));
        assert!((heading(1.5) - heading(4.0)).abs() < 0.05);
    }

    fn hill(h: f64) -> World {
        let mut w = open(&[dvec2(-1.0, 0.0)]);
        w.table.reliefs.push(Relief::Bump { c: DVec2::ZERO, radii: DVec2::splat(0.4), h });
        w
    }

    #[test]
    fn la_loma_regresa_un_tiro_debil_y_deja_pasar_uno_fuerte() {
        let end = |speed| {
            let mut w = hill(0.04);
            w.shoot(0, DVec2::X, speed, 0.0, 0.4);
            run(&mut w);
            w.balls[0].pos.x
        };
        assert!(end(1.1) < -0.3, "{}", end(1.1));
        assert!(end(1.9) > 0.3, "{}", end(1.9));
    }

    #[test]
    fn la_loma_desvia_hacia_afuera_y_el_hoyo_hacia_adentro() {
        let side = |h| {
            let mut w = hill(h);
            w.balls[0].pos.y = 0.15;
            w.shoot(0, DVec2::X, 2.0, 0.0, 0.4);
            let mut ev = vec![];
            while w.balls[0].pos.x < 0.4 {
                w.step(&mut ev);
            }
            w.balls[0].vel.y
        };
        assert!(side(0.03) > 0.1 && side(-0.03) < -0.1);
    }

    #[test]
    fn el_hoyo_atrapa_un_tiro_debil() {
        let mut w = hill(-0.04);
        w.shoot(0, DVec2::X, 1.0, 0.0, 0.4);
        run(&mut w);
        assert!(w.balls[0].pos.length() < 0.15, "{}", w.balls[0].pos);
    }

    #[test]
    fn la_guia_coincide_con_el_tiro() {
        let mut w = hill(0.03);
        w.balls[0].pos.y = 0.1;
        let p = w.preview(0, DVec2::X, 2.0, 0.0, 0.0, 0.3);
        assert!(p.cut && p.hit.is_none());
        w.shoot(0, DVec2::X, 2.0, 0.0, 0.0);
        let mut ev = vec![];
        for q in &p.path {
            assert!(w.balls[0].pos.distance(q.truncate()) < 1e-9);
            w.step(&mut ev);
        }

        // En plano llega completa hasta la bola y dice hacia dónde sale.
        let mut w = open(&[DVec2::ZERO, dvec2(1.2, R)]);
        let p = w.preview(0, DVec2::X, 3.0, 0.0, 0.0, 0.3);
        let (_, dir) = p.hit.unwrap().ball.unwrap();
        w.shoot(0, DVec2::X, 3.0, 0.0, 0.0);
        while ev.is_empty() {
            w.step(&mut ev);
        }
        assert!(!p.cut && w.balls[1].vel.normalize().dot(dir) > 0.9999);
        assert!((p.hit.unwrap().at.x - (1.2 - 3f64.sqrt() * R)).abs() < 0.004);
    }

    /// Rampa que termina en x = 0 y tira hacia +x.
    fn jump(speed: f64, change: impl Fn(&mut World)) -> (World, Vec<Event>) {
        let mut w = open(&[dvec2(-0.6, 0.0)]);
        w.table.size = dvec2(9.0, 9.0);
        w.table.add_ramp(dvec2(-0.22, 0.0), DVec2::ZERO, 0.1, 0.035);
        change(&mut w);
        w.shoot(0, DVec2::X, speed, 0.0, 0.4);
        let ev = run(&mut w);
        (w, ev)
    }

    #[test]
    fn el_salto_libra_el_hueco_solo_con_fuerza() {
        let pit = |w: &mut World| w.table.pits.push([dvec2(0.04, -0.5), dvec2(0.22, 0.5)]);
        let (w, ev) = jump(3.0, pit);
        assert!(w.balls[0].on_table && w.balls[0].pos.x > 0.3, "{ev:?}");
        let (w, ev) = jump(1.4, pit);
        assert!(!w.balls[0].on_table && ev.contains(&Event::Fell { ball: 0 }), "{ev:?}");
    }

    #[test]
    fn el_salto_libra_la_cerca_y_a_otra_bola() {
        let fence = |w: &mut World| {
            let (a, b) = (dvec2(0.12, -1.0), dvec2(0.12, 1.0));
            w.table.walls.push(Wall { a, b, top: [WALL_TOP; 2], face: false });
        };
        assert!(jump(3.0, fence).0.balls[0].pos.x > 0.3);
        assert!(jump(1.4, fence).0.balls[0].pos.x < 0.12);
        let ball = |w: &mut World| w.balls.push(Ball::at(dvec2(0.13, 0.0)));
        assert!(!jump(4.5, ball).1.iter().any(|e| matches!(e, Event::Balls { .. })));
        assert!(jump(1.4, ball).1.iter().any(|e| matches!(e, Event::Balls { .. })));
    }

    #[test]
    fn los_costados_de_la_rampa_chocan() {
        for (from, dir) in [(dvec2(-0.05, 0.4), DVec2::NEG_Y), (dvec2(0.4, 0.0), DVec2::NEG_X)] {
            let mut w = open(&[from]);
            w.table.add_ramp(dvec2(-0.22, 0.0), DVec2::ZERO, 0.1, 0.035);
            w.shoot(0, dir, 2.0, 0.0, 0.0);
            let ev = run(&mut w);
            assert!(ev.iter().any(|e| matches!(e, Event::Cushion { .. })), "{from}");
            assert_eq!(w.table.ground(w.balls[0].pos).0, 0.0);
        }
    }

    #[test]
    fn varias_bolas_en_un_hoyo_se_quedan_quietas() {
        for k in 0..40 {
            let mut w = hill(-0.04);
            for i in 0..3 {
                let a = i as f64 * 2.1 + k as f64 * 0.16;
                w.balls.push(Ball::at(DVec2::from_angle(a) * (0.08 + 0.004 * k as f64)));
            }
            w.shoot(0, dvec2(1.0, 0.002 * k as f64), 1.6, 0.0, 0.0);
            run(&mut w);
        }
    }

    #[test]
    fn la_pendiente_es_la_derivada_de_la_altura() {
        let (min, max) = (dvec2(-0.3, -0.2), dvec2(0.3, 0.4));
        let t = Table {
            reliefs: vec![
                Relief::Bump { c: dvec2(0.1, 0.0), radii: dvec2(0.4, 0.3), h: -0.03 },
                Relief::Mesa { min, max, ramp: 0.15, h: 0.03 },
            ],
            ..Default::default()
        };
        for k in 0..400 {
            let p = dvec2((k % 20) as f64 * 0.04 - 0.39, (k / 20) as f64 * 0.04 - 0.37);
            let (e, g) = (1e-6, t.ground(p).1);
            let d = |v: DVec2| (t.ground(p + v * e).0 - t.ground(p - v * e).0) / (2.0 * e);
            assert!((g - dvec2(d(DVec2::X), d(DVec2::Y))).length() < 1e-5, "{p}");
        }
    }

    #[test]
    fn la_corriente_se_lleva_la_bola() {
        let mut w = with(Surface { drag: 2.5, flow: dvec2(0.0, 0.8), ..CLOTH });
        w.shoot(0, DVec2::X, 1.5, 0.0, 0.0);
        let mut ev = vec![];
        for _ in 0..240 * 4 {
            w.step(&mut ev);
        }
        let v = w.balls[0].vel;
        assert!(v.x.abs() < 0.1 && v.y > 0.4, "{v}");
    }

    #[test]
    fn un_poste_en_movimiento_empuja_sin_atravesar() {
        let mut w = open(&[dvec2(0.3, 0.0)]);
        let path = Path::Slide { a: DVec2::ZERO, b: dvec2(0.6, 0.0), period: 2.0 };
        w.table.movers.push(Mover { path, r: 0.03 });
        let mut ev = vec![];
        for _ in 0..240 * 3 {
            w.step(&mut ev);
            let d = w.balls[0].pos.distance(w.table.movers[0].at(w.time));
            assert!(d > 0.03 + R - 1e-6, "{d}");
        }
        assert!(w.balls[0].pos.x > 0.6);
    }

    #[test]
    fn el_empuje_desvia_pero_no_mueve_lo_quieto() {
        let mut w = with(Surface { push: DVec2::Y, ..CLOTH });
        let mut ev = vec![];
        w.step(&mut ev);
        assert_eq!(w.balls[0], Ball::at(DVec2::ZERO));
        w.shoot(0, DVec2::X, 2.0, 0.0, 0.0);
        for _ in 0..240 {
            w.step(&mut ev);
        }
        assert!(w.balls[0].pos.y > 0.2);
    }
}
