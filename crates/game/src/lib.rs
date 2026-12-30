//! Reglas: meter las bolas en orden con la menor cantidad de tiros.
use glam::DVec2;
use physics::{Ball, DT, Event, Preview, R, World};

pub mod levels;
pub use levels::{Built, Kind, LEVELS, Level};

pub const MAX_SPEED: f64 = 5.0;
/// Cuánto de la curva enseña la guía de tiro, en metros. Más es más fácil.
pub const GUIDE_CURVE: f64 = 0.35;

/// Fuerza del tiro según cuánto se jaló el taco, de 0 a 1. Suave al principio
/// para afinar los tiros cortos.
pub fn strength(pull: f64) -> f64 {
    0.03 + 0.97 * pull.clamp(0.0, 1.0).powi(2)
}

/// Estrellas al terminar: 3 bajo par, 2 en el par, 1 por terminar.
pub fn stars(score: u32, par: u32) -> u32 {
    match score.cmp(&par) {
        std::cmp::Ordering::Less => 3,
        std::cmp::Ordering::Equal => 2,
        std::cmp::Ordering::Greater => 1,
    }
}

#[derive(Clone)]
pub struct Game {
    pub level: usize,
    pub world: World,
    /// Tipo y fuerza de cada zona, en el mismo orden que `world.table.zones`.
    pub kinds: Vec<(Kind, usize)>,
    spots: Vec<DVec2>,
    pub strokes: u32,
    pub penalties: u32,
    playing: bool,
    waited: f64,
    returns: Vec<usize>,
}

/// Lo que pasó durante un avance, para sonido y mensajes.
#[derive(Default, Clone, Copy, Debug)]
pub struct Report {
    pub ball_hit: f64,
    pub cushion_hit: f64,
    pub potted: u32,
    pub scratch: bool,
    pub wrong: bool,
    pub fell: bool,
    pub landed: f64,
}

impl Game {
    pub fn new(level: usize) -> Self {
        let level = level.min(LEVELS.len() - 1);
        let Built { table, kinds, spots } = (LEVELS[level].build)();
        let balls = spots.iter().map(|p| Ball::at(*p)).collect();
        Game {
            level,
            world: World { table, balls, time: 0.0 },
            kinds,
            spots,
            strokes: 0,
            penalties: 0,
            playing: false,
            waited: 0.0,
            returns: vec![],
        }
    }

    /// Número de la bola que toca meter; `None` si ya no queda ninguna.
    pub fn target(&self) -> Option<usize> {
        (1..self.world.balls.len())
            .find(|&i| self.world.balls[i].on_table || self.returns.contains(&i))
    }
    pub fn ready(&self) -> bool {
        !self.playing && self.target().is_some()
    }
    pub fn won(&self) -> bool {
        !self.playing && self.target().is_none()
    }
    pub fn score(&self) -> u32 {
        self.strokes + self.penalties
    }

    pub fn shoot(&mut self, dir: DVec2, power: f64, side: f64, top: f64) -> bool {
        if !self.ready() || dir.length_squared() == 0.0 || power <= 0.0 {
            return false;
        }
        self.strokes += 1;
        // Si la blanca cae, regresa a donde estaba antes del tiro, como en golf.
        self.spots[0] = self.world.balls[0].pos;
        self.playing = true;
        self.waited = 0.0;
        self.world.shoot(0, dir, power.min(1.0) * MAX_SPEED, side, top);
        true
    }

    /// Guía de tiro con la fuerza y el efecto elegidos.
    pub fn preview(&self, dir: DVec2, power: f64, side: f64, top: f64) -> Preview {
        self.world.preview(0, dir, power.min(1.0) * MAX_SPEED, side, top, GUIDE_CURVE)
    }

    pub fn step(&mut self) -> Report {
        let mut r = Report::default();
        if !self.playing {
            // Los postes y las ráfagas siguen mientras se apunta: el momento del tiro cuenta.
            self.world.time += DT;
            return r;
        }
        let mut events = vec![];
        self.world.step(&mut events);
        for e in events {
            match e {
                Event::Balls { speed, .. } => r.ball_hit = r.ball_hit.max(speed),
                Event::Cushion { speed, .. } => r.cushion_hit = r.cushion_hit.max(speed),
                Event::Landed { speed, .. } => r.landed = r.landed.max(speed),
                Event::Fell { ball } => {
                    r.fell = true;
                    self.penalties += 1;
                    self.returns.push(ball);
                }
                Event::Pocketed { ball, .. } => {
                    r.potted += 1;
                    if ball == 0 {
                        r.scratch = true;
                    } else if self.target().is_some_and(|t| t < ball) {
                        r.wrong = true;
                    } else {
                        continue;
                    }
                    self.penalties += 1;
                    self.returns.push(ball);
                }
            }
        }
        // Una bola en el camino de un poste todavía va a recibir un golpe.
        let blocked = |b: &Ball| b.on_table && self.world.table.movers.iter().any(|m| m.sweeps(b.pos));
        self.waited = if self.world.moving() { 0.0 } else { self.waited + DT };
        if self.waited > 20.0 || self.waited > 0.0 && !self.world.balls.iter().any(blocked) {
            self.playing = false;
            for i in std::mem::take(&mut self.returns) {
                self.world.balls[i] = Ball::at(self.free_spot(self.spots[i]));
            }
        }
        r
    }

    /// El lugar libre más cercano a `p`.
    fn free_spot(&self, p: DVec2) -> DVec2 {
        let t = &self.world.table;
        let free = |q: DVec2| {
            q.cmpgt(DVec2::splat(R * 1.1)).all()
                && q.cmplt(t.size - R * 1.1).all()
                && self.world.balls.iter().all(|b| !b.on_table || b.pos.distance(q) > 2.05 * R)
                // En una pendiente no se quedaría quieta.
                && t.ground(q).1.length() < 0.02
                && !t.in_pit(q)
                && !t.movers.iter().any(|m| m.sweeps(q))
                && t.posts.iter().all(|c| c.c.distance(q) > c.r + 1.05 * R)
                && t.pockets.iter().all(|c| c.c.distance(q) > c.r + R)
                && t.walls.iter().all(|w| {
                    let ab = w.b - w.a;
                    let u = ((q - w.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                    (w.a + ab * u).distance(q) > 1.05 * R
                })
        };
        (0..2000)
            .map(|k| p + DVec2::from_angle(k as f64 * 2.4) * (k as f64).sqrt() * R * 0.5)
            .find(|q| free(*q))
            .unwrap_or(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec2;

    fn settle(g: &mut Game) {
        for _ in 0..240 * 120 {
            if !g.playing {
                return;
            }
            g.step();
        }
        panic!("la mesa no se detuvo");
    }

    /// Miles de tiros a toda potencia: nada se sale, se encima ni da NaN.
    #[test]
    fn nada_se_escapa() {
        for level in 0..LEVELS.len() {
            for k in 0..300 {
                let mut g = Game::new(level);
                let a = k as f64 * 0.0157 * 2.0;
                let (side, top) = ((k as f64).sin(), (k as f64 * 1.7).cos());
                g.shoot(DVec2::from_angle(a), 0.3 + (k % 8) as f64 * 0.1, side, top);
                settle(&mut g);
                let on: Vec<_> = g.world.balls.iter().filter(|b| b.on_table).collect();
                for (i, b) in on.iter().enumerate() {
                    let (p, s) = (b.pos, g.world.table.size);
                    // En la boca de una tronera el centro puede acercarse más al borde.
                    let near = g.world.table.pockets.iter().any(|c| c.c.distance(p) < c.r + 2.0 * R);
                    let m = if near { 0.0 } else { R * 0.99 };
                    assert!(p.cmpgt(DVec2::splat(m)).all(), "{level} {k} {p}");
                    assert!(p.cmplt(s - m).all(), "{level} {k} {p}");
                    for c in &on[i + 1..] {
                        assert!(c.pos.distance(p) > 2.0 * R - 1e-6, "{level} {k}");
                    }
                }
            }
        }
    }

    #[test]
    fn los_niveles_empiezan_despejados() {
        for l in 0..LEVELS.len() {
            let g = Game::new(l);
            for (i, p) in g.spots.iter().enumerate() {
                let mut alone = g.clone();
                alone.world.balls[i].on_table = false;
                assert_eq!(alone.free_spot(*p), *p, "nivel {} bola {i}", l + 1);
            }
        }
    }

    #[test]
    fn los_desniveles_no_tocan_paredes_ni_troneras() {
        for (l, level) in LEVELS.iter().enumerate() {
            let t = (level.build)().table;
            let flat = |p: DVec2| assert_eq!(t.ground(p).0, 0.0, "nivel {} en {p}", l + 1);
            for w in t.walls.iter().filter(|w| !w.face) {
                (0..=20).for_each(|k| flat(w.a.lerp(w.b, k as f64 / 20.0)));
            }
            t.pockets.iter().for_each(|p| (0..12).for_each(|k| flat(p.c + DVec2::from_angle(k as f64 * 0.53) * p.r)));
        }
    }

    #[test]
    fn ningun_tiro_se_eterniza() {
        for l in 0..LEVELS.len() {
            for k in 0..720 {
                let mut g = Game::new(l);
                g.shoot(DVec2::from_angle(k as f64 * 0.00873), 0.2 + 0.2 * (k % 5) as f64, 0.0, 0.0);
                let mut n = 0;
                while g.playing {
                    g.step();
                    n += 1;
                    assert!(n < 240 * 20, "nivel {} tiro {k}", l + 1);
                }
            }
        }
    }

    #[test]
    fn estrellas_y_nombres_de_niveles() {
        assert_eq!([3, 4, 5].map(|s| stars(s, 4)), [3, 2, 1]);
        let ids: std::collections::HashSet<_> = LEVELS.iter().map(|l| l.id).collect();
        assert_eq!(ids.len(), LEVELS.len());
    }

    /// Desde cualquier lugar de la mesa se puede volver a cualquier otro sin saltar.
    /// Si no, la blanca o una bola podrían quedar atrapadas del lado equivocado.
    #[test]
    fn nadie_queda_atrapado() {
        for (l, level) in LEVELS.iter().enumerate() {
            let t = (level.build)().table;
            let (nx, ny) = (50i32, 90i32);
            let at = |i: i32, j: i32| dvec2(i as f64 + 0.5, j as f64 + 0.5) * 0.02;
            let free = |i: i32, j: i32| {
                let p = at(i, j);
                p.cmpgt(DVec2::splat(R)).all()
                    && p.cmplt(t.size - R).all()
                    && !t.in_pit(p)
                    && t.posts.iter().all(|c| c.c.distance(p) > c.r + R)
                    && t.walls.iter().all(|w| {
                        let ab = w.b - w.a;
                        let u = ((p - w.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                        (w.a + ab * u).distance(p) > R
                    })
                    // Encima de una rampa siempre se puede rodar hacia atrás.
                    && t.reliefs.iter().all(|r| !matches!(r, physics::Relief::Ramp { .. }) || r.at(p).0 == 0.0)
            };
            let all: Vec<_> =
                (0..nx).flat_map(|i| (0..ny).map(move |j| (i, j))).filter(|c| free(c.0, c.1)).collect();
            let mut seen = std::collections::HashSet::from([all[0]]);
            let mut todo = vec![all[0]];
            while let Some((i, j)) = todo.pop() {
                for c in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
                    if free(c.0, c.1) && seen.insert(c) {
                        todo.push(c);
                    }
                }
            }
            assert_eq!(seen.len(), all.len(), "nivel {}", l + 1);
        }
    }

    #[test]
    fn mismo_tiro_mismo_resultado() {
        let play = || {
            let mut g = Game::new(LEVELS.len() - 1);
            g.shoot(dvec2(0.1, -1.0), 0.8, 0.3, -0.4);
            settle(&mut g);
            g.world.balls
        };
        assert_eq!(play(), play());
    }

    /// Deja solo la blanca y dos bolas alineadas con la tronera de arriba a la izquierda.
    fn corner(ball: usize) -> Game {
        let mut g = Game::new(0);
        for b in &mut g.world.balls[1..] {
            b.pos = dvec2(0.85, 0.5 + b.pos.x * 0.8);
        }
        g.world.balls[1].pos = dvec2(0.8, 1.2);
        g.world.balls[2].pos = dvec2(0.8, 1.4);
        g.world.balls[3].pos = dvec2(0.8, 1.6);
        g.world.balls[0].pos = dvec2(0.4, 0.4);
        g.world.balls[ball].pos = dvec2(0.2, 0.2);
        g
    }

    #[test]
    fn en_orden_cuenta_y_fuera_de_orden_regresa() {
        let mut g = corner(1);
        g.shoot(dvec2(-1.0, -1.0), 0.35, 0.0, -0.6);
        settle(&mut g);
        assert_eq!((g.target(), g.score()), (Some(2), 1));

        let mut g = corner(2);
        g.shoot(dvec2(-1.0, -1.0), 0.35, 0.0, -0.6);
        settle(&mut g);
        assert_eq!((g.target(), g.score()), (Some(1), 2));
        assert!(g.world.balls[2].on_table);
    }

    #[test]
    fn la_blanca_regresa_con_castigo() {
        let mut g = corner(1);
        g.world.balls[1].pos = dvec2(0.8, 1.2);
        let from = g.world.balls[0].pos;
        g.shoot(dvec2(-1.0, -1.0), 0.4, 0.0, 0.0);
        settle(&mut g);
        assert!(g.world.balls[0].on_table && g.world.balls[0].pos.distance(from) < 0.1);
        assert_eq!(g.score(), 2);
    }
}
