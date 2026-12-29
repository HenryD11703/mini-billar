//! Físicas de billar. Unidades SI: metros, segundos, radianes.
//! El plano de la mesa es XY; Z apunta hacia arriba.
use glam::{DVec2, DVec3, dvec2};

pub const R: f64 = 0.028575;
pub const G: f64 = 9.81;
pub const DT: f64 = 1.0 / 240.0;
const BALL_E: f64 = 0.95;
const BALL_MU: f64 = 0.06;
const WALL_E: f64 = 0.8;
const WALL_MU: f64 = 0.2;
const REST: f64 = 0.004;

#[derive(Clone, Copy, Debug)]
pub struct Surface {
    /// Fricción mientras la bola desliza.
    pub slide: f64,
    /// Resistencia mientras rueda.
    pub roll: f64,
    /// Arrastre proporcional a la velocidad (1/s).
    pub drag: f64,
    /// Aceleración del viento o la corriente (m/s²).
    pub push: DVec2,
}

pub const CLOTH: Surface = Surface { slide: 0.2, roll: 0.012, drag: 0.0, push: DVec2::ZERO };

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
}

#[derive(Clone, Copy, Debug)]
pub struct Circle {
    pub c: DVec2,
    pub r: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub size: DVec2,
    pub walls: Vec<Wall>,
    pub posts: Vec<Circle>,
    pub pockets: Vec<Circle>,
    pub zones: Vec<Zone>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub pos: DVec2,
    pub vel: DVec2,
    pub spin: DVec3,
    pub on_table: bool,
}

impl Ball {
    pub fn at(pos: DVec2) -> Self {
        Ball { pos, vel: DVec2::ZERO, spin: DVec3::ZERO, on_table: true }
    }
    /// Velocidad del punto que toca el paño.
    pub fn slip(&self) -> DVec2 {
        self.vel + dvec2(-self.spin.y, self.spin.x) * R
    }
    pub fn moving(&self) -> bool {
        self.on_table && (self.vel != DVec2::ZERO || self.spin != DVec3::ZERO)
    }
    fn stop(&mut self) {
        self.vel = DVec2::ZERO;
        self.spin = DVec3::ZERO;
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
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub table: Table,
    pub balls: Vec<Ball>,
}

#[derive(Clone, Copy)]
enum Hit {
    Balls(usize, usize),
    /// Bola contra algo fijo; la normal apunta hacia la bola.
    Fixed(usize, DVec2),
}

/// Tiempo hasta que un punto que se mueve llega a distancia `r` del origen.
fn toi(d: DVec2, v: DVec2, r: f64) -> Option<f64> {
    let b = d.dot(v);
    if b >= 0.0 {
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

    /// Tiro. `side` y `top` son el punto de golpe, de -1 a 1.
    pub fn shoot(&mut self, i: usize, dir: DVec2, speed: f64, side: f64, top: f64) {
        let d = dir.normalize_or_zero();
        let off = dvec2(side, top).clamp_length_max(1.0) * 0.5;
        let w = 2.5 * speed / R;
        let b = &mut self.balls[i];
        b.vel = d * speed;
        b.spin = DVec3::new(-d.y * off.y * w, d.x * off.y * w, -off.x * w);
    }

    /// Avanza un paso fijo `DT`.
    pub fn step(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.balls.len() {
            if self.balls[i].moving() {
                let s = self.surface_at(self.balls[i].pos);
                forces(&mut self.balls[i], s);
            }
        }
        let mut left = DT;
        // Si se agota el límite, las bolas esperan al siguiente paso: nunca atraviesan nada.
        for _ in 0..256 {
            let next = self.next_hit(left);
            let t = next.map_or(left, |n| n.0);
            self.advance(t, events);
            left -= t;
            match next {
                Some((_, hit)) => self.resolve(hit, events),
                None => break,
            }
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

    fn fixed_hit(&self, p: DVec2, v: DVec2) -> Option<(f64, DVec2)> {
        let mut best: Option<(f64, DVec2)> = None;
        let mut add = |t: f64, n: DVec2| {
            if best.is_none_or(|b| t < b.0) {
                best = Some((t, n));
            }
        };
        for w in &self.table.walls {
            let ab = w.b - w.a;
            let mut n = ab.perp().normalize();
            let mut dist = (p - w.a).dot(n);
            if dist < 0.0 {
                n = -n;
                dist = -dist;
            }
            let vn = v.dot(n);
            if vn < 0.0 {
                let t = ((dist - R) / -vn).max(0.0);
                let u = (p + v * t - w.a).dot(ab) / ab.length_squared();
                if (0.0..=1.0).contains(&u) {
                    add(t, n);
                }
            }
            for e in [w.a, w.b] {
                if let Some(t) = toi(p - e, v, R) {
                    add(t, (p + v * t - e).normalize());
                }
            }
        }
        for c in &self.table.posts {
            if let Some(t) = toi(p - c.c, v, R + c.r) {
                add(t, (p + v * t - c.c).normalize());
            }
        }
        best
    }

    fn next_hit(&self, max: f64) -> Option<(f64, Hit)> {
        let mut best: Option<(f64, Hit)> = None;
        let mut add = |t: f64, h: Hit| {
            if t <= max && best.is_none_or(|b| t < b.0) {
                best = Some((t, h));
            }
        };
        for (i, a) in self.balls.iter().enumerate().filter(|(_, b)| b.on_table) {
            if a.vel != DVec2::ZERO
                && let Some((t, n)) = self.fixed_hit(a.pos, a.vel)
            {
                add(t, Hit::Fixed(i, n));
            }
            for (j, b) in self.balls.iter().enumerate().skip(i + 1).filter(|(_, b)| b.on_table) {
                if let Some(t) = toi(b.pos - a.pos, b.vel - a.vel, 2.0 * R) {
                    add(t, Hit::Balls(i, j));
                }
            }
        }
        best
    }

    fn resolve(&mut self, hit: Hit, events: &mut Vec<Event>) {
        match hit {
            Hit::Balls(i, j) => {
                let (mut a, mut b) = (self.balls[i], self.balls[j]);
                let n = (b.pos - a.pos).normalize();
                let t = n.perp();
                let rel = a.vel - b.vel;
                let vn = rel.dot(n).max(0.0);
                let e = if vn < 0.02 { 0.0 } else { BALL_E };
                let jn = 0.5 * (1.0 + e) * vn;
                let s = rel.dot(t) + R * (a.spin.z + b.spin.z);
                let jt = (-s / 7.0).clamp(-BALL_MU * jn, BALL_MU * jn);
                a.vel += t * jt - n * jn;
                b.vel += n * jn - t * jt;
                a.spin.z += 2.5 / R * jt;
                b.spin.z += 2.5 / R * jt;
                self.balls[i] = a;
                self.balls[j] = b;
                events.push(Event::Balls { a: i, b: j, speed: vn });
            }
            Hit::Fixed(i, n) => {
                let b = &mut self.balls[i];
                let vn = (-b.vel.dot(n)).max(0.0);
                let e = if vn < 0.02 { 0.0 } else { WALL_E };
                let jn = (1.0 + e) * vn;
                let t = n.perp();
                let s = b.vel.dot(t) - R * b.spin.z;
                let jt = (-s * 2.0 / 7.0).clamp(-WALL_MU * jn, WALL_MU * jn);
                b.vel += n * jn + t * jt;
                b.spin.z -= 2.5 / R * jt;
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
        let mut best = (self.fixed_hit(p, d).map_or(9.0, |h| h.0), None);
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

fn forces(b: &mut Ball, s: Surface) {
    // El empuje se apaga en bolas casi quietas para que la mesa pueda detenerse.
    b.vel += s.push * (b.vel.length() / 0.3).min(1.0) * DT;
    b.vel *= (-s.drag * DT).exp();

    let u = b.slip();
    let speed = u.length();
    let limit = 3.5 * s.slide * G * DT;
    if speed > limit {
        b.floor_impulse(-u / speed * s.slide * G * DT);
    } else {
        b.floor_impulse(-u * 2.0 / 7.0);
        let v = b.vel.length();
        let slow = (v - s.roll * G * DT).max(0.0);
        if slow < REST {
            b.stop();
            return;
        }
        b.vel *= slow / v;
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
        World { table: Table::default(), balls: balls.iter().map(|p| Ball::at(*p)).collect() }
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
        assert!(dist(Surface { roll: 0.12, ..CLOTH }).x < cloth * 0.4);
        assert!(dist(Surface { drag: 1.5, ..CLOTH }).x < cloth * 0.4);
        assert!(dist(Surface { slide: 0.01, roll: 0.004, ..CLOTH }).x > cloth * 1.5);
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
