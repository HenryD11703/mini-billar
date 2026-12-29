//! Busca soluciones para confirmar que cada nivel se puede terminar.
use game::{Game, LEVELS};
use glam::DVec2;
use physics::Relief;

/// Distancia a lo que sigue. Si hay un hueco en medio, lo que cuenta es quedar
/// en posición de tomar una rampa.
fn far(g: &Game) -> f64 {
    let Some(t) = g.target() else { return 0.0 };
    let (cue, ball, table) = (g.world.balls[0].pos, g.world.balls[t].pos, &g.world.table);
    if !(0..50).any(|k| table.in_pit(cue.lerp(ball, k as f64 / 50.0))) {
        return cue.distance(ball);
    }
    let runs = table.reliefs.iter().filter_map(|r| match r {
        Relief::Ramp { a, b, .. } => Some(cue.distance(*a - (*b - *a).normalize() * 0.3)),
        _ => None,
    });
    3.0 + runs.fold(3.0, f64::min)
}

fn main() {
    for l in 0..LEVELS.len() {
        let mut g = Game::new(l);
        while let Some(t) = g.target() {
            if g.score() > 12 {
                break;
            }
            let (mut best, mut pots, n) = (None::<(f64, Game)>, 0, 360 * 5 * 3);
            for k in 0..n {
                let mut s = g.clone();
                let dir = DVec2::from_angle((k % 360) as f64 * std::f64::consts::TAU / 360.0);
                let power = [0.2, 0.35, 0.5, 0.7, 1.0][k / 360 % 5];
                s.shoot(dir, power, 0.0, [-0.7, 0.0, 0.7][k / 1800]);
                while !s.ready() && !s.won() {
                    s.step();
                }
                let clean = s.penalties == g.penalties;
                let done = s.target() != Some(t);
                pots += (done && clean) as u32;
                let left = s.target().map_or(0, |x| 10 - x);
                let v = left as f64 + far(&s) * 0.1 + (!clean as u8) as f64 * 5.0;
                if best.as_ref().is_none_or(|b| v < b.0) {
                    best = Some((v, s));
                }
            }
            println!("  bola {t}: entra en {:.1}% de {n} tiros", 100.0 * pots as f64 / n as f64);
            g = best.unwrap().1;
        }
        println!("{}: {} tiros, par {}, ganado: {}", LEVELS[l].name, g.score(), LEVELS[l].par, g.won());
    }
}
