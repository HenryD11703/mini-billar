//! Juega cada nivel para confirmar que se puede ganar y estimar su par.
//!
//! `solve [desde] [hasta] [personas]`. Sin personas juega una vez con puntería perfecta.
//! Con personas juega esa cantidad de partidas de alguien simulado: su tiro sale con error, y por eso elige
//! el que mejor aguanta ese error y no el ideal.
use game::{Game, LEVELS};
use glam::DVec2;
use physics::Relief;
use std::f64::consts::TAU;

const ANGLES: usize = 360;
const POWERS: [f64; 5] = [0.2, 0.35, 0.5, 0.7, 1.0];
const TOPS: [f64; 3] = [-0.7, 0.0, 0.7];
/// Error de la persona simulada: grados de dirección y fracción de fuerza.
const AIM: f64 = 0.6;
const FORCE: f64 = 0.05;
const LIMIT: u32 = 25;
/// Tiros que la persona considera en serio y ensayos mentales de cada uno.
const IDEAS: usize = 24;
const TRIES: usize = 8;

/// Distancia a lo que sigue. Si hay un hueco en medio, lo que cuenta es quedar
/// en posición de tomar una rampa.
fn far(g: &Game) -> f64 {
    let Some(t) = g.target() else { return 0.0 };
    let (cue, ball, table) = (g.world.balls[0].pos, g.world.balls[t].pos, &g.world.table);
    if !(0..50).any(|k| table.in_pit(cue.lerp(ball, k as f64 / 50.0))) {
        return cue.distance(ball);
    }
    let runs = table.reliefs.iter().filter_map(|r| match r {
        // Solo sirve una rampa que tenga la blanca detrás y sin otro hueco en medio.
        Relief::Ramp { a, b, .. } if (cue - *a).dot(*b - *a) < 0.0 => {
            let start = *a - (*b - *a).normalize() * 0.15;
            let blocked = (0..50).any(|k| table.in_pit(cue.lerp(start, k as f64 / 50.0)));
            (!blocked).then(|| cue.distance(start))
        }
        _ => None,
    });
    // Cada hueco que falta por cruzar pesa más que cualquier distancia.
    let pits = table.pits.iter().filter(|q| (0..50).any(|k| {
        let p = cue.lerp(ball, k as f64 / 50.0);
        p.cmpge(q[0]).all() && p.cmple(q[1]).all()
    }));
    3.0 * pits.count() as f64 + runs.fold(2.0, f64::min)
}

fn play(g: &Game, angle: f64, power: f64, top: f64) -> Game {
    let mut s = g.clone();
    s.shoot(DVec2::from_angle(angle), power, 0.0, top);
    while !s.ready() && !s.won() {
        s.step();
    }
    s
}

struct Noise(u64);
impl Noise {
    /// Aproximadamente normal, de media 0 y desviación 1.
    fn next(&mut self) -> f64 {
        (0..12).map(|_| {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as f64 / (1u64 << 31) as f64
        }).sum::<f64>() - 6.0
    }
}

/// Tiros usados y, si no terminó, cuántas bolas faltaron.
fn run(level: usize, human: Option<u64>) -> (u32, usize) {
    let mut g = Game::new(level);
    let mut noise = Noise(human.unwrap_or(0) * 7919 + level as u64);
    while let Some(t) = g.target() {
        if g.score() >= LIMIT {
            return (g.score(), g.world.balls.len() - t);
        }
        let value = |shot: [f64; 3]| {
            let s = play(&g, shot[0], shot[1], shot[2]);
            let left = s.target().map_or(0, |x| 10 - x) as f64;
            left + far(&s) * 0.1 + (s.penalties - g.penalties) as f64 * 1.5
        };
        let tops: &[f64] = if human.is_some() { &[0.0] } else { &TOPS };
        let mut shots = vec![];
        for k in 0..ANGLES * POWERS.len() * tops.len() {
            let shot = [
                (k % ANGLES) as f64 * TAU / ANGLES as f64,
                POWERS[k / ANGLES % POWERS.len()],
                tops[k / ANGLES / POWERS.len()],
            ];
            shots.push((value(shot), shot));
        }
        shots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut miss = |s: [f64; 3]| {
            [s[0] + (noise.next() * AIM).to_radians(), s[1] * (1.0 + noise.next() * FORCE), s[2]]
        };
        let mut shot = shots[0].1;
        if human.is_some() {
            let mean = |s: [f64; 3], miss: &mut dyn FnMut([f64; 3]) -> [f64; 3]| {
                (0..TRIES).map(|_| value(miss(s))).sum::<f64>()
            };
            let ideas: Vec<_> = shots[..IDEAS].iter().map(|s| (mean(s.1, &mut miss), s.1)).collect();
            shot = ideas.iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
            shot = miss(shot);
        }
        g = play(&g, shot[0], shot[1], shot[2]);
    }
    (g.score(), 0)
}

fn main() {
    let mut args = std::env::args().skip(1).map(|a| a.parse::<usize>().unwrap());
    let from = args.next().unwrap_or(1).max(1) - 1;
    let to = args.next().unwrap_or(LEVELS.len()).min(LEVELS.len());
    let people = args.next().unwrap_or(0) as u64;
    for l in from..to {
        let games = if people == 0 { vec![None] } else { (1..=people).map(Some).collect() };
        let threads: Vec<_> =
            games.into_iter().map(|h| std::thread::spawn(move || run(l, h))).collect();
        let mut all: Vec<_> = threads.into_iter().map(|h| h.join().unwrap()).collect();
        all.sort();
        let used: Vec<_> = all.iter().map(|r| r.0).collect();
        let lost = all.iter().filter(|r| r.1 > 0).count();
        println!(
            "{:2}. {:15} par {} | tiros {used:?}, mediana {}{}",
            l + 1, LEVELS[l].name, LEVELS[l].par, used[used.len() / 2],
            if lost > 0 { format!(" | SIN TERMINAR: {lost}") } else { String::new() },
        );
    }
}
